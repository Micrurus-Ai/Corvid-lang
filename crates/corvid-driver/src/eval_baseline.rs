//! The committed eval baseline (B49 E3): each eval's score and each of its
//! assertions' scores, kept in `.corvid-evals/<file>.json` beside the
//! source and reviewed in the pull request that changes it, as
//! `.corvid-snapshots/` are. `corvid test` compares a run with it, and a
//! lower score fails the run. See `docs/proposals/evals-in-the-build.md`.

use corvid_vm::TestExecution;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The schema name every baseline file carries.
pub const EVAL_BASELINE_SCHEMA: &str = "corvid.eval_baseline.v1";

/// Scores are compared with this much slack, so a score written to the
/// file and read back is never a regression of itself.
const SCORE_EPSILON: f64 = 1e-9;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EvalBaseline {
    pub schema: String,
    pub evals: Vec<BaselineEval>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaselineEval {
    pub name: String,
    pub score: f64,
    pub assertions: Vec<BaselineAssertion>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BaselineAssertion {
    pub label: String,
    pub score: f64,
}

/// Why an eval regressed against the baseline.
#[derive(Debug, Clone, PartialEq)]
pub enum EvalRegressionKind {
    /// Its score is below the baseline's; the assertions whose score fell
    /// are listed with their current and baseline scores.
    Lower { score: f64, baseline: f64, assertions: Vec<(String, f64, f64)> },
    /// It is in the baseline but no longer in the file.
    Removed,
    /// It is not in the baseline and does not pass every assertion.
    NewAndFailing { score: f64 },
}

#[derive(Debug, Clone, PartialEq)]
pub struct EvalBaselineRegression {
    pub eval: String,
    pub kind: EvalRegressionKind,
}

/// Where the baseline of the source at `path` is kept.
pub fn eval_baseline_path(path: &Path) -> PathBuf {
    let base = path.parent().unwrap_or_else(|| Path::new("."));
    let stem = path.file_stem().and_then(|stem| stem.to_str()).unwrap_or("suite");
    base.join(".corvid-evals").join(format!("{stem}.json"))
}

impl EvalBaseline {
    /// The baseline a run's evals give.
    pub fn of(evals: &[TestExecution]) -> Self {
        EvalBaseline {
            schema: EVAL_BASELINE_SCHEMA.to_string(),
            evals: evals
                .iter()
                .map(|eval| BaselineEval {
                    name: eval.name.clone(),
                    score: eval.score(),
                    assertions: eval
                        .assertions
                        .iter()
                        .map(|assertion| BaselineAssertion { label: assertion.label.clone(), score: assertion.score() })
                        .collect(),
                })
                .collect(),
        }
    }

    /// The baseline at `path`, `Ok(None)` when there is none, or why it
    /// cannot be read. An unreadable baseline is refused, never treated as
    /// absent, so a corrupted file cannot switch the gate off.
    pub fn read(path: &Path) -> Result<Option<Self>, String> {
        let text = match std::fs::read_to_string(path) {
            Ok(text) => text,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("cannot read the eval baseline `{}`: {error}", path.display())),
        };
        let baseline: EvalBaseline = serde_json::from_str(&text)
            .map_err(|error| format!("the eval baseline `{}` is not valid: {error}", path.display()))?;
        if baseline.schema != EVAL_BASELINE_SCHEMA {
            return Err(format!(
                "the eval baseline `{}` has schema `{}`; this corvid reads `{EVAL_BASELINE_SCHEMA}`",
                path.display(),
                baseline.schema
            ));
        }
        Ok(Some(baseline))
    }

    pub fn write(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        text.push('\n');
        std::fs::write(path, text)
    }

    /// The evals of a run that regressed against this baseline.
    pub fn regressions(&self, evals: &[TestExecution]) -> Vec<EvalBaselineRegression> {
        let mut out = Vec::new();
        for eval in evals {
            let score = eval.score();
            match self.evals.iter().find(|base| base.name == eval.name) {
                Some(base) if score + SCORE_EPSILON < base.score => {
                    // Assertions are matched in order, by label, so two
                    // with the same label are still told apart.
                    let mut assertions = Vec::new();
                    for (index, assertion) in eval.assertions.iter().enumerate() {
                        let same_label_before =
                            eval.assertions[..index].iter().filter(|a| a.label == assertion.label).count();
                        let baseline = base.assertions.iter().filter(|a| a.label == assertion.label).nth(same_label_before);
                        if let Some(baseline) = baseline {
                            if assertion.score() + SCORE_EPSILON < baseline.score {
                                assertions.push((assertion.label.clone(), assertion.score(), baseline.score));
                            }
                        }
                    }
                    out.push(EvalBaselineRegression {
                        eval: eval.name.clone(),
                        kind: EvalRegressionKind::Lower { score, baseline: base.score, assertions },
                    });
                }
                Some(_) => {}
                None if !eval.passed() => out.push(EvalBaselineRegression {
                    eval: eval.name.clone(),
                    kind: EvalRegressionKind::NewAndFailing { score },
                }),
                None => {}
            }
        }
        for base in &self.evals {
            if !evals.iter().any(|eval| eval.name == base.name) {
                out.push(EvalBaselineRegression { eval: base.name.clone(), kind: EvalRegressionKind::Removed });
            }
        }
        out
    }
}
