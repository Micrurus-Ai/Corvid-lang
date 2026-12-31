use crate::errors::{InterpError, InterpErrorKind};
use crate::interp::Interpreter;
use crate::step::{StepAction, StepEvent};
use crate::value::Value;
use corvid_ast::Span;
use corvid_ir::IrPrompt;
use corvid_types::Type;

use super::PromptCallResult;

impl<'ir> Interpreter<'ir> {
    /// Ask one stage, as a call to that prompt is asked: its inputs held
    /// to their rules before the model is called, and its cost charged. An
    /// earlier stage's answer is an input here, and the bound `@budget`
    /// counts for a stage rests on those rules.
    async fn ask_stage(&mut self, stage: &'ir IrPrompt, args: &[Value], span: Span) -> Result<PromptCallResult, InterpError> {
        Self::check_refined_arguments(&stage.name, &stage.params, args, span)?;
        let answered = self.dispatch_prompt(stage, &stage.name, args, span).await?;
        if !answered.cost_charged && !matches!(&stage.return_ty, Type::Stream(_)) {
            self.charge_cost(answered.cost, span)?;
        }
        Ok(answered)
    }

    pub(super) async fn dispatch_adversarial_prompt(
        &mut self,
        prompt: &'ir IrPrompt,
        callee_name: &str,
        arg_values: &[Value],
        rendered: String,
        span: Span,
    ) -> Result<PromptCallResult, InterpError> {
        let spec = prompt
            .adversarial
            .as_ref()
            .expect("adversarial prompt strategy must be present");
        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::BeforePromptCall {
                    prompt_name: callee_name.to_string(),
                    rendered: rendered.clone(),
                    model: None,
                    input_confidence: super::super::effect_compose::composed_confidence(arg_values),
                    span,
                    env: self.env_snapshot(),
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value =
                    self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                        InterpError::new(
                            InterpErrorKind::Marshal(format!(
                                "prompt `{callee_name}` override: {e}"
                            )),
                            span,
                        )
                    })?;
                return Ok(PromptCallResult {
                    confidence: super::super::effect_compose::prompt_effective_confidence(
                        prompt, &value,
                    ),
                    tokens: super::super::effect_compose::estimate_tokens(
                        &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                    ),
                    cost: prompt.effect_cost,
                    value,
                    cost_charged: false,
                });
            }
        }

        let pipeline_start = std::time::Instant::now();
        let proposer = self.prompt_by_id(spec.proposer_def_id, &spec.proposer_name, span)?;
        let proposed = self.ask_stage(proposer, arg_values, span).await?;
        let challenger = self.prompt_by_id(spec.challenger_def_id, &spec.challenger_name, span)?;
        let challenge = self.ask_stage(challenger, &[proposed.value.clone()], span).await?;
        let adjudicator =
            self.prompt_by_id(spec.adjudicator_def_id, &spec.adjudicator_name, span)?;
        let verdict = self.ask_stage(adjudicator, &[proposed.value.clone(), challenge.value.clone()], span).await?;

        let proposed_json = self.answer_model_json(&proposed.value, &proposer.return_ty, span)?;
        let challenge_json = self.answer_model_json(&challenge.value, &challenger.return_ty, span)?;
        let verdict_json = self.answer_model_json(&verdict.value, &adjudicator.return_ty, span)?;
        // The verdict is read and recorded by the runtime, which native
        // code calls too.
        self.runtime
            .record_adversarial_verdict(callee_name, &proposed_json, &challenge_json, &verdict_json)
            .map_err(|e| InterpError::new(InterpErrorKind::Runtime(e), span))?;

        if self.should_yield_boundary() {
            let action = self
                .maybe_yield(StepEvent::AfterPromptCall {
                    prompt_name: callee_name.to_string(),
                    result: self.recorded_answer_json(&verdict.value, &prompt.return_ty, span)?,
                    result_confidence: proposed
                        .confidence
                        .min(challenge.confidence)
                        .min(verdict.confidence),
                    elapsed_ms: pipeline_start.elapsed().as_millis() as u64,
                    span,
                })
                .await?;
            if let StepAction::Override(val) = action {
                let value =
                    self.whole_answer_value(&prompt.return_ty, val).map_err(|e| {
                        InterpError::new(
                            InterpErrorKind::Marshal(format!(
                                "prompt `{callee_name}` override: {e}"
                            )),
                            span,
                        )
                    })?;
                return Ok(PromptCallResult {
                    confidence: super::super::effect_compose::prompt_effective_confidence(
                        prompt, &value,
                    ),
                    tokens: super::super::effect_compose::estimate_tokens(
                        &self.answer_model_json(&value, &prompt.return_ty, span)?.to_string(),
                    ),
                    cost: super::super::add_spend(super::super::add_spend(proposed.cost, challenge.cost, span)?, verdict.cost, span)?,
                    value,
                    cost_charged: true,
                });
            }
        }

        Ok(PromptCallResult {
            value: verdict.value,
            cost: super::super::add_spend(super::super::add_spend(proposed.cost, challenge.cost, span)?, verdict.cost, span)?,
            confidence: proposed
                .confidence
                .min(challenge.confidence)
                .min(verdict.confidence),
            tokens: proposed.tokens + challenge.tokens + verdict.tokens,
            cost_charged: true,
        })
    }
}
