//! Top-level dispatch tree — slice 20j-A1 commit 11f.
//!
//! Owns one entry point [`run`] that takes the parsed [`Cli`]
//! and dispatches into the per-command modules
//! ([`crate::commands::*`], [`crate::build_cmd`],
//! [`crate::run_cmd`], [`crate::verify_cmd`],
//! [`crate::doctor_cmd`], [`crate::migrate_cmd`],
//! [`crate::package_cmd`], plus the auxiliary `*_cmd` modules
//! that already lived as siblings: `abi_cmd`, `approver_cmd`,
//! `audit_cmd`, `auth_cmd`, `approvals_cmd`, `bench_cmd`,
//! `bind_cmd`, `bundle_cmd`, `capsule_cmd`, `claim_cmd`,
//! `connectors_cmd`, `contract_cmd`, `deploy_cmd`,
//! `observe_cmd`, `observe_helpers_cmd`, `receipt_cmd`,
//! `repl_cmd`, `routing_report`, `stacked_cmd`, `tour`,
//! `trace_cmd`, `trace_dag`, `trace_diff`, `upgrade_cmd`).
//!
//! Domain-specific wrapper dispatchers live under `dispatch/*` and
//! are re-exported here so the top-level match stays flat.

use anyhow::{Context, Result};
use std::path::PathBuf;

use crate::approvals_cmd;
use crate::auth_cmd;
use crate::build_cmd::cmd_build;
use crate::cli::jobs::{
    JobsApprovalCommand, JobsCheckpointCommand, JobsCommand, JobsLimitCommand, JobsLoopCommand,
    JobsScheduleCommand,
};
use crate::cli::migrate::MigrateCommand;
use crate::cli::observe::ObserveCommand;
use crate::cli::package::PackageCommand;
use crate::cli::root::{
    AbiCommand, AppCommand, ApprovalsCommand, ApproverCommand, AuthCommand, AuthKeysCommand,
    BenchCommand, BundleCommand, CapsuleCommand, ClaimCommand, Cli, Command, ConnectorsCommand,
    ConnectorsOauthCommand, ContractCommand, DeployCommand, GenerateCommand, OpsCommand,
    ReceiptCommand, ReleaseCommand, ReviewQueueCommand, TraceCommand, UpgradeCommand,
};
use crate::commands::eval::*;
use crate::commands::jobs::*;
use crate::commands::misc::*;
use crate::commands::test::*;
use crate::doctor_cmd::cmd_doctor;
use crate::format::{
    approval_summary_value, approvals_inspect_summary, approvals_queue_summary, audit_event_value,
};
use crate::migrate_target::{self, MigrateRequest};
use crate::migrate_plan_cmd::cmd_migrate_plan;
use crate::package_cmd::{
    cmd_add_package, cmd_package_metadata, cmd_package_publish, cmd_package_verify_lock,
    cmd_package_verify_registry, cmd_remove_package, cmd_update_package,
};
use crate::project_source::resolve_project_source;
use crate::run_cmd::cmd_run;
use crate::serve_cmd::cmd_serve;
use crate::verify_cmd::cmd_verify;
use crate::{
    abi_cmd, approver_cmd, audit_cmd, graph_cmd, bench_cmd, bind_cmd, bundle_cmd, capsule_cmd, claim_cmd,
    connectors_cmd, contract_cmd, deploy_cmd, eval_cmd, jobs_explain_cmd, lineage_cmd, observe_cmd,
    ops_cmd, receipt_cmd, release_cmd, replay, review_queue_cmd, test_from_traces, tour, trace_cmd,
    trace_dag, trace_diff, upgrade_cmd,
};

mod approvals;
mod auth;
mod connectors;
pub(crate) use approvals::cmd_approvals;
pub(crate) use auth::cmd_auth;
pub(crate) use connectors::cmd_connectors;

/// Dispatch the parsed CLI into the per-command implementations.
/// Returns the process exit code; the caller wraps it in
/// `std::process::ExitCode`.
pub(crate) fn run(cli: Cli) -> Result<u8> {
    match cli.command {
        Some(Command::New {
            name,
            web,
            with_python_tools,
        }) => cmd_new(&name, with_python_tools, web),
        Some(Command::Check { file, native }) => cmd_check(&resolve_project_source(file)?, native),
        Some(Command::Graph { file, agent, format }) => {
            graph_cmd::run_graph(&resolve_project_source(file)?, agent.as_deref(), format)
        },
        Some(Command::Fmt { files, check }) => crate::fmt_cmd::run(files, check),
        Some(Command::Add(kind)) => match kind {
            crate::cli::root::AddCommand::Skill {
                source,
                yes,
                publisher_key,
            } => crate::commands::add::cmd_add_skill(&source, yes, publisher_key.as_deref()),
            crate::cli::root::AddCommand::Mcp {
                name,
                cmd,
                url,
                trusted,
            } => crate::commands::add::cmd_add_mcp(&name, &cmd, url.as_deref(), trusted),
            crate::cli::root::AddCommand::Connector { provider } => {
                crate::commands::add::cmd_add_connector(&provider)
            }
            crate::cli::root::AddCommand::Package { spec, registry } => {
                cmd_add_package(&spec, registry.as_deref())
            }
        },
        Some(Command::Mcp(kind)) => match kind {
            crate::cli::root::McpCommand::Serve { path } => crate::compiler_mcp::cmd_mcp_serve(&path),
            crate::cli::root::McpCommand::Regen { name } => {
                crate::commands::add::cmd_mcp_regen(&name)
            }
        },
        Some(Command::Skill(kind)) => match kind {
            crate::cli::root::SkillCommand::Sign { dir, key } => {
                crate::commands::add::cmd_skill_sign(&dir, key.as_deref())
            }
            crate::cli::root::SkillCommand::Update { name, yes } => {
                crate::commands::add::cmd_skill_update(&name, yes)
            }
        },
        Some(Command::Build {
            file,
            target,
            with_tools_lib,
            header,
            abi_descriptor,
            all_artifacts,
            sign,
            key_id,
            python_from,
            for_tests,
        }) => {
            let file = resolve_project_source(file)?;
            cmd_build(
                &file,
                &target,
                with_tools_lib.as_deref(),
                header,
                abi_descriptor,
                all_artifacts,
                sign.as_deref(),
                key_id.as_deref(),
                python_from.as_deref(),
                for_tests,
            )
        }
        Some(Command::Run {
            file,
            target,
            with_tools_lib,
            mode,
            live,
            record,
            for_tests,
            show_engine,
            args,
        }) => {
            let file = resolve_project_source(file)?;
            if record {
                crate::answers_cmd::refuse_without_a_trace(&file)?;
            }
            if live {
                // One run asks the configured model (B21), as
                // `CORVID_MODEL` overrides the model for one run.
                std::env::set_var("CORVID_ANSWERS", "live");
            }
            let code = cmd_run(&file, &target, with_tools_lib.as_deref(), mode.as_deref(), show_engine, &args, for_tests)?;
            if record {
                crate::answers_cmd::record_from_last_run(&file)?;
            }
            Ok(code)
        }
        Some(Command::Act { action, file, json, mode, server, token_file, for_tests, fields }) => {
            let file = resolve_project_source(file)?;
            let remote = server.zip(token_file);
            let remote = remote.as_ref().map(|(server, token)| crate::act_remote::Remote { server: server.as_str(), token_file: token.as_path() });
            crate::act_cmd::cmd_act(&file, &action, json.as_deref(), mode.as_deref(), remote, for_tests, &fields)
        }
        Some(Command::Serve {
            access_log,
            file,
            listen,
            host,
            port,
            with_tools_cdylib,
            mode,
            dev_sign_in,
            for_tests,
        }) => {
            let file = resolve_project_source(file)?;
            let composed_listen = compose_serve_listen(&listen, host.as_deref(), port);
            cmd_serve(
                &file,
                &composed_listen,
                with_tools_cdylib.as_deref(),
                mode.as_deref(),
                access_log,
                dev_sign_in,
                for_tests,
            )
        }
        Some(Command::Dev { file, listen, out }) => {
            crate::dev_cmd::cmd_dev(file.as_deref(), &listen, out.as_deref())
        }
        Some(Command::Test {
            target,
            meta,
            site_out,
            count,
            model,
            update_snapshots,
            live,
            update_baseline,
            only,
            from_traces,
            from_traces_source,
            replay_model,
            only_dangerous,
            only_prompt,
            only_tool,
            since,
            promote,
            flake_detect,
        }) => {
            if let Some(dir) = from_traces {
                test_from_traces::run_test_from_traces(test_from_traces::TestFromTracesArgs {
                    trace_dir: &dir,
                    source: from_traces_source.as_deref(),
                    replay_model: replay_model.as_deref(),
                    only_dangerous,
                    only_prompt: only_prompt.as_deref(),
                    only_tool: only_tool.as_deref(),
                    since: since.as_deref(),
                    promote,
                    flake_detect,
                })
            } else {
                cmd_test(
                    target.as_deref(),
                    meta,
                    site_out.as_deref(),
                    count,
                    &model,
                    update_snapshots,
                    live,
                    update_baseline,
                    only.as_deref(),
                )
            }
        }
        Some(Command::Verify {
            corpus,
            shrink,
            json,
        }) => cmd_verify(corpus.as_deref(), shrink.as_deref(), json),
        Some(Command::EffectDiff { before, after }) => cmd_effect_diff(&before, &after),
        Some(Command::AddDimension { spec, registry }) => {
            cmd_add_dimension(&spec, registry.as_deref())
        }
        Some(Command::Remove { name }) => cmd_remove_package(&name),
        Some(Command::Update { spec, registry }) => cmd_update_package(&spec, registry.as_deref()),
        Some(Command::RoutingReport {
            since,
            since_commit,
            json,
            trace_dir,
        }) => cmd_routing_report(
            trace_dir.as_deref(),
            since.as_deref(),
            since_commit.as_deref(),
            json,
        ),
        Some(Command::CostFrontier {
            prompt,
            since,
            since_commit,
            json,
            trace_dir,
        }) => cmd_cost_frontier(
            &prompt,
            trace_dir.as_deref(),
            since.as_deref(),
            since_commit.as_deref(),
            json,
        ),
        Some(Command::Tour { list, topic }) => tour::cmd_tour(list, topic.as_deref()),
        Some(Command::ImportSummary { file, json }) => cmd_import_summary(&file, json),
        Some(Command::Eval {
            inputs,
            source,
            swap_model,
            max_spend,
            golden_traces,
            promote_out,
        }) => eval_cmd::run_eval(
            &inputs,
            source.as_deref(),
            swap_model.as_deref(),
            max_spend,
            golden_traces.as_deref(),
            promote_out.as_deref(),
        ),
        Some(Command::EvalDrift {
            baseline,
            candidate,
            explain,
        }) => cmd_eval_drift(baseline, candidate, explain),
        Some(Command::EvalFromFeedback {
            feedback,
            trace_dir,
            out,
        }) => cmd_eval_from_feedback(feedback, trace_dir, out),
        Some(Command::Replay {
            trace,
            source,
            model,
            mutate,
        }) => replay::run_replay(
            &trace,
            source.as_deref(),
            model.as_deref(),
            mutate.as_deref(),
        ),
        Some(Command::Abi { command }) => match command {
            AbiCommand::Dump { library } => abi_cmd::run_dump(&library),
            AbiCommand::Hash { source } => abi_cmd::run_hash(&source),
            AbiCommand::Verify {
                library,
                expected_hash,
            } => abi_cmd::run_verify(&library, &expected_hash),
        },
        Some(Command::Bind {
            language,
            descriptor,
            out,
        }) => bind_cmd::run_bind(&language, &descriptor, &out),
        Some(Command::Bundle { command }) => match command {
            BundleCommand::Verify { path, rebuild } => bundle_cmd::run_verify(&path, rebuild),
            BundleCommand::Diff { old, new, json } => bundle_cmd::run_diff(&old, &new, json),
            BundleCommand::Audit {
                path,
                question,
                json,
            } => bundle_cmd::run_audit(&path, question.as_deref(), json),
            BundleCommand::Explain { path, json } => bundle_cmd::run_explain(&path, json),
            BundleCommand::Report { path, format, json } => {
                bundle_cmd::run_report(&path, &format, json)
            }
            BundleCommand::Query {
                path,
                delta,
                predecessor,
                json,
            } => bundle_cmd::run_query(&path, &delta, predecessor.as_deref(), json),
            BundleCommand::Lineage { path, json } => bundle_cmd::run_lineage(&path, json),
            BundleCommand::ReplayTrace { library, trace } => {
                bundle_cmd::run_replay_trace_subprocess(&library, &trace)
            }
        },
        Some(Command::Approver { command }) => match command {
            ApproverCommand::Check {
                approver,
                max_budget_usd,
            } => approver_cmd::run_check(&approver, max_budget_usd),
            ApproverCommand::Simulate {
                approver,
                site_label,
                args,
                max_budget_usd,
            } => approver_cmd::run_simulate(&approver, &site_label, &args, max_budget_usd),
            ApproverCommand::Card {
                site_label,
                args,
                format,
            } => approver_cmd::run_card(&site_label, &args, format),
        },
        Some(Command::Capsule { command }) => match command {
            CapsuleCommand::Create { trace, cdylib, out } => {
                capsule_cmd::run_create(&trace, &cdylib, out.as_deref())
            }
            CapsuleCommand::Replay { capsule } => capsule_cmd::run_replay(&capsule),
        },
        Some(Command::Trace { command }) => match command {
            TraceCommand::List { trace_dir } => trace_cmd::run_list(trace_dir.as_deref()),
            TraceCommand::Show {
                id_or_path,
                trace_dir,
            } => trace_cmd::run_show(&id_or_path, trace_dir.as_deref()),
            TraceCommand::Dag {
                id_or_path,
                trace_dir,
            } => trace_dag::run_dag(&id_or_path, trace_dir.as_deref()),
            TraceCommand::Lineage {
                id_or_path,
                trace_dir,
            } => lineage_cmd::run_lineage(&id_or_path, trace_dir.as_deref()),
        },
        Some(Command::Observe { command }) => match command {
            ObserveCommand::List { trace_dir } => observe_cmd::run_list(trace_dir.as_deref()),
            ObserveCommand::Show {
                id_or_path,
                trace_dir,
            } => observe_cmd::run_show(&id_or_path, trace_dir.as_deref()),
            ObserveCommand::Drift {
                baseline,
                candidate,
                json,
            } => observe_cmd::run_drift(&baseline, &candidate, json),
            ObserveCommand::Explain {
                trace_id,
                trace_dir,
            } => cmd_observe_explain(trace_id, trace_dir),
            ObserveCommand::CostOptimise {
                agent,
                trace_dir,
                top_n,
            } => cmd_observe_cost_optimise(agent, trace_dir, top_n),
        },
        Some(Command::TraceDiff {
            base_sha,
            head_sha,
            path,
            traces,
            narrative,
            format,
            sign,
            sign_key_id,
            policy,
            stack,
            no_replay_skip,
        }) => {
            let parsed = narrative
                .parse::<trace_diff::NarrativeMode>()
                .map_err(anyhow::Error::msg)
                .and_then(|narrative_mode| {
                    trace_diff::OutputFormat::parse(&format)
                        .map_err(anyhow::Error::msg)
                        .map(|format| (narrative_mode, format))
                })
                .and_then(|(narrative_mode, format)| {
                    stack
                        .as_deref()
                        .map(trace_diff::parse_stack_spec)
                        .transpose()
                        .map_err(anyhow::Error::msg)
                        .map(|stack_spec| (narrative_mode, format, stack_spec))
                });
            match parsed {
                Ok((narrative_mode, format, stack_spec)) => {
                    trace_diff::run_trace_diff(trace_diff::TraceDiffArgs {
                        base_sha: &base_sha,
                        head_sha: &head_sha,
                        source_path: &path,
                        trace_dir: traces.as_deref(),
                        narrative_mode,
                        format,
                        sign_key_path: sign.as_deref(),
                        sign_key_id: sign_key_id.as_deref(),
                        policy_path: policy.as_deref(),
                        stack_spec,
                        no_replay_skip,
                    })
                }
                Err(e) => Err(e),
            }
        }
        Some(Command::Receipt { command }) => match command {
            ReceiptCommand::Show { hash } => receipt_cmd::run_show(&hash),
            ReceiptCommand::Verify { envelope, key } => receipt_cmd::run_verify(&envelope, &key),
            ReceiptCommand::VerifyAbi { cdylib, key } => receipt_cmd::run_verify_abi(&cdylib, &key),
        },
        Some(Command::Package { command }) => match command {
            PackageCommand::Metadata {
                source,
                name,
                version,
                signature,
                json,
            } => cmd_package_metadata(&source, &name, &version, signature.as_deref(), json),
            PackageCommand::VerifyRegistry { registry, json } => {
                cmd_package_verify_registry(&registry, json)
            }
            PackageCommand::VerifyLock { json } => cmd_package_verify_lock(json),
            PackageCommand::Publish {
                source,
                name,
                version,
                out,
                url_base,
                input,
                key,
                key_id,
            } => {
                let seed = input.read("--key", key)?;
                if seed.len() != 64 || corvid_hex::decode(&seed).is_err() {
                    anyhow::bail!("The signing seed is invalid. Supply 64 hexadecimal digits with --key-file or --key-env.");
                }
                cmd_package_publish(&source, &name, &version, &out, &url_base, &seed, &key_id)
            }
        },
        Some(Command::Claim {
            command,
            explain,
            json,
            cdylib,
            key,
            source,
        }) => match command {
            Some(ClaimCommand::Audit {
                inventory,
                json,
                explain_failures,
            }) => {
                claim_cmd::run_claim_audit(&inventory, json, explain_failures)
            }
            None => {
                if let Some(cdylib) = cdylib {
                    claim_cmd::run_claim_explain(
                        &cdylib,
                        explain,
                        json,
                        key.as_deref(),
                        source.as_deref(),
                    )
                } else {
                    Err(anyhow::anyhow!(
                        "`corvid claim --explain` requires a cdylib path"
                    ))
                }
            }
        },
        Some(Command::Repl) => cmd_repl(),
        Some(Command::Doctor) => cmd_doctor(),
        Some(Command::Ship { app, plan, connector_mode, to, name, access, region, volume_size, yes, rollback, image_only, tag }) => {
            crate::ship_cmd::cmd_ship(&app, &crate::ship_cmd::ShipArgs {
                plan,
                connector_mode: connector_mode.as_deref(),
                to: to.as_deref(),
                name: name.as_deref(),
                access: access.as_deref(),
                region: region.as_deref(),
                volume_size: volume_size.as_deref(),
                yes,
                rollback,
                image_only,
                tag: tag.as_deref(),
            })
        }
        Some(Command::Audit { file, json }) => audit_cmd::run_audit(&file, json),
        Some(Command::Deploy { command }) => match command {
            DeployCommand::Package { app, out, cdylib, connector_mode } => {
                let out = out.unwrap_or_else(|| app.join("target").join("deploy-package"));
                deploy_cmd::run_package(&app, &out, cdylib.as_deref(), crate::run_cmd::parse_connector_mode(connector_mode.as_deref())?).map(|_| 0)
            }
            DeployCommand::Compose { app, out, connector_mode } => {
                let out = out.unwrap_or_else(|| app.join("target").join("compose"));
                deploy_cmd::run_compose(&app, &out, crate::run_cmd::parse_connector_mode(connector_mode.as_deref())?).map(|_| 0)
            }
            DeployCommand::Paas { app, out, connector_mode } => {
                let out = out.unwrap_or_else(|| app.join("target").join("paas"));
                deploy_cmd::run_paas(&app, &out, crate::run_cmd::parse_connector_mode(connector_mode.as_deref())?).map(|_| 0)
            }
            DeployCommand::K8s { app, out, connector_mode } => {
                let out = out.unwrap_or_else(|| app.join("target").join("k8s"));
                deploy_cmd::run_k8s(&app, &out, crate::run_cmd::parse_connector_mode(connector_mode.as_deref())?).map(|_| 0)
            }
            DeployCommand::Systemd { app, out, connector_mode } => {
                let out = out.unwrap_or_else(|| app.join("target").join("systemd"));
                deploy_cmd::run_systemd(&app, &out, crate::run_cmd::parse_connector_mode(connector_mode.as_deref())?).map(|_| 0)
            }
            DeployCommand::Tailor { app, json } => deploy_cmd::run_tailor(&app, json),
        },
        Some(Command::Beta { command }) => match command {
            crate::cli::beta::BetaCommand::SynthesizeFeedback { reports, json } => {
                crate::beta_cmd::run_synthesize_feedback(&reports, json)
            }
        },
        Some(Command::Release { command }) => match command {
            ReleaseCommand::Build {
                channel,
                version,
                out,
            } => {
                let out = out.unwrap_or_else(|| {
                    PathBuf::from("target")
                        .join("release")
                        .join(channel.as_str())
                });
                release_cmd::run_release(&channel, version.as_deref(), &out).map(|_| 0)
            }
            ReleaseCommand::Notes { from, to, out } => {
                release_cmd::run_release_notes(&from, &to, out.as_deref()).map(|_| 0)
            }
            ReleaseCommand::Nightly { version, out } => {
                let out = out.unwrap_or_else(|| {
                    PathBuf::from("target").join("release").join("nightly")
                });
                release_cmd::run_release("nightly", version.as_deref(), &out).map(|_| 0)
            }
            ReleaseCommand::Beta { version, out } => {
                let out = out.unwrap_or_else(|| {
                    PathBuf::from("target").join("release").join("beta")
                });
                release_cmd::run_release("beta", version.as_deref(), &out).map(|_| 0)
            }
            ReleaseCommand::Stable { version, out } => {
                let out = out.unwrap_or_else(|| {
                    PathBuf::from("target").join("release").join("stable")
                });
                release_cmd::run_release("stable", version.as_deref(), &out).map(|_| 0)
            }
        },
        Some(Command::Upgrade { command }) => match command {
            UpgradeCommand::Check {
                path,
                json,
                claims_current,
                claims_target,
            } => upgrade_cmd::run_check(
                &path,
                json,
                claims_current.as_deref(),
                claims_target.as_deref(),
            ),
            UpgradeCommand::Apply { path, json } => upgrade_cmd::run_apply(&path, json),
            UpgradeCommand::RefreshStd { path } => upgrade_cmd::run_refresh_std(&path),
            UpgradeCommand::Assist { path, json } => upgrade_cmd::run_assist(&path, json),
        },
        Some(Command::Migrate { command }) => match command {
            MigrateCommand::Plan { source, dir, dry_run, scratch, in_its_own_schema, in_schema } => {
                // As `check`, `run` and `test` do: the project's program.
                let source = crate::project_source::resolve_project_source(source)?;
                let against = match (scratch, in_its_own_schema, in_schema) {
                    (Some(variable), _, _) => crate::migrate_plan_cmd::PlanAgainst::Scratch(variable),
                    (None, true, _) => crate::migrate_plan_cmd::PlanAgainst::Schema(crate::migrate_plan_schema::PlanningSchema::ItsOwn),
                    (None, false, Some(name)) => crate::migrate_plan_cmd::PlanAgainst::Schema(crate::migrate_plan_schema::PlanningSchema::Named(name)),
                    (None, false, None) => crate::migrate_plan_cmd::PlanAgainst::Nothing,
                };
                cmd_migrate_plan(&source, &dir, dry_run, against)
            }
            MigrateCommand::Rekey { program, dry_run, batch } => crate::migrate_rekey_cmd::cmd_migrate_rekey(&program, dry_run, batch),
            MigrateCommand::Status { dir, state, database, dry_run, details, program } => migrate_target::run(
                MigrateRequest { action: "status", dir: &dir, down_dir: None, state: &state, dry_run, details, program: None },
                database.as_deref(),
                program.as_deref(),
            ),
            MigrateCommand::Up { dir, state, database, dry_run, details, program } => migrate_target::run(
                MigrateRequest { action: "up", dir: &dir, down_dir: None, state: &state, dry_run, details, program: None },
                database.as_deref(),
                program.as_deref(),
            ),
            MigrateCommand::Down { dir, down_dir, state, database, dry_run, details, program } => migrate_target::run(
                // `down` has no sentence yet (market readiness 61a), so it keeps its fields.
                MigrateRequest { action: "down", dir: &dir, down_dir: Some(&down_dir), state: &state, dry_run, details, program: None },
                database.as_deref(),
                program.as_deref(),
            ),
        },
        Some(Command::Keys { command }) => match command {
            crate::cli::keys::KeysCommand::New => crate::keys_cmd::cmd_keys_new(),
        },
        Some(Command::Schedule { command }) => match command {
            crate::cli::schedule::ScheduleCommand::Run {
                source,
                state,
                workers,
                lease_ttl_ms,
                poll_ms,
                max_runtime_ms,
                max_missed_per_schedule,
                with_tools_cdylib,
                for_tests,
            } => crate::commands::schedule::cmd_schedule_run(
                &source,
                &state,
                workers,
                lease_ttl_ms,
                poll_ms,
                max_runtime_ms,
                max_missed_per_schedule,
                with_tools_cdylib.as_deref(),
                for_tests,
            ),
        },
        Some(Command::Jobs { command }) => match command {
            JobsCommand::Enqueue {
                state,
                task,
                payload,
                input_schema,
                max_retries,
                budget_usd,
                effect_summary,
                replay_key,
                idempotency_key,
                delay_ms,
                source,
            } => cmd_jobs_enqueue(
                &state,
                &task,
                &payload,
                input_schema,
                max_retries,
                budget_usd,
                effect_summary,
                replay_key,
                idempotency_key,
                delay_ms,
                source.as_deref(),
            ),
            JobsCommand::RunOne {
                state,
                output_kind,
                output_fingerprint,
                fail_kind,
                fail_fingerprint,
                retry_base_ms,
            } => cmd_jobs_run_one(
                &state,
                output_kind,
                output_fingerprint,
                fail_kind,
                fail_fingerprint,
                retry_base_ms,
            ),
            JobsCommand::Run {
                state,
                source,
                workers,
                lease_ttl_ms,
                idle_poll_ms,
                max_runtime_ms,
                with_tools_cdylib,
                for_tests,
            } => cmd_jobs_run(
                &state,
                source.as_deref(),
                workers,
                lease_ttl_ms,
                idle_poll_ms,
                max_runtime_ms,
                with_tools_cdylib.as_deref(),
                for_tests,
            ),
            JobsCommand::Replay {
                source,
                job,
                trace_dir,
                state,
            } => cmd_jobs_replay(&source, &job, &trace_dir, state.as_deref()),
            JobsCommand::Inspect { state, job } => cmd_jobs_inspect(&state, &job),
            JobsCommand::Retry { state, job } => cmd_jobs_retry(&state, &job),
            JobsCommand::Cancel { state, job } => cmd_jobs_cancel(&state, &job),
            JobsCommand::Pause { state, reason } => cmd_jobs_pause(&state, reason.as_deref()),
            JobsCommand::Resume { state } => cmd_jobs_resume(&state),
            JobsCommand::Drain { state, reason } => cmd_jobs_drain(&state, reason.as_deref()),
            JobsCommand::ExportTrace { state, job, out } => {
                cmd_jobs_export_trace(&state, &job, out.as_deref())
            }
            JobsCommand::WaitApproval {
                state,
                worker_id,
                lease_ttl_ms,
                approval_id,
                approval_expires_ms,
                approval_reason,
            } => cmd_jobs_wait_approval(
                &state,
                &worker_id,
                lease_ttl_ms,
                &approval_id,
                approval_expires_ms,
                &approval_reason,
            ),
            JobsCommand::Approvals { state } => cmd_jobs_approvals(&state),
            JobsCommand::Approval { command } => match command {
                JobsApprovalCommand::Decide {
                    state,
                    job,
                    approval_id,
                    decision,
                    actor,
                    reason,
                } => cmd_jobs_approval_decide(&state, &job, &approval_id, decision, &actor, reason),
                JobsApprovalCommand::Audit { state, job } => cmd_jobs_approval_audit(&state, &job),
            },
            JobsCommand::Loop { command } => match command {
                JobsLoopCommand::Limits {
                    state,
                    job,
                    max_steps,
                    max_wall_ms,
                    max_spend_usd,
                    max_tool_calls,
                } => cmd_jobs_loop_limits(
                    &state,
                    &job,
                    max_steps,
                    max_wall_ms,
                    max_spend_usd,
                    max_tool_calls,
                ),
                JobsLoopCommand::Record {
                    state,
                    job,
                    steps,
                    wall_ms,
                    spend_usd,
                    tool_calls,
                    actor,
                } => cmd_jobs_loop_record(
                    &state, &job, steps, wall_ms, spend_usd, tool_calls, &actor,
                ),
                JobsLoopCommand::Usage { state, job } => cmd_jobs_loop_usage(&state, &job),
                JobsLoopCommand::Heartbeat {
                    state,
                    job,
                    actor,
                    message,
                } => cmd_jobs_loop_heartbeat(&state, &job, &actor, message),
                JobsLoopCommand::StallPolicy {
                    state,
                    job,
                    stall_after_ms,
                    action,
                } => cmd_jobs_loop_stall_policy(&state, &job, stall_after_ms, action),
                JobsLoopCommand::CheckStall { state, job, actor } => {
                    cmd_jobs_loop_check_stall(&state, &job, &actor)
                }
            },
            JobsCommand::Schedule { command } => match command {
                JobsScheduleCommand::Add {
                    state,
                    id,
                    cron,
                    zone,
                    task,
                    payload,
                    max_retries,
                    budget_usd,
                    effect_summary,
                    replay_key_prefix,
                    missed_policy,
                } => cmd_jobs_schedule_add(
                    &state,
                    &id,
                    &cron,
                    &zone,
                    &task,
                    &payload,
                    max_retries,
                    budget_usd,
                    effect_summary,
                    replay_key_prefix,
                    missed_policy,
                ),
                JobsScheduleCommand::List { state } => cmd_jobs_schedule_list(&state),
                JobsScheduleCommand::Recover {
                    state,
                    max_missed_per_schedule,
                } => cmd_jobs_schedule_recover(&state, max_missed_per_schedule),
            },
            JobsCommand::Limit { command } => match command {
                JobsLimitCommand::Set {
                    state,
                    scope,
                    task,
                    max_leased,
                } => cmd_jobs_limit_set(&state, scope, task.as_deref(), max_leased),
                JobsLimitCommand::List { state } => cmd_jobs_limit_list(&state),
            },
            JobsCommand::Checkpoint { command } => match command {
                JobsCheckpointCommand::Add {
                    state,
                    job,
                    kind,
                    label,
                    payload,
                    payload_fingerprint,
                    step_sequence,
                } => cmd_jobs_checkpoint_add(
                    &state,
                    &job,
                    kind,
                    &label,
                    &payload,
                    payload_fingerprint,
                    step_sequence,
                ),
                JobsCheckpointCommand::List { state, job } => {
                    cmd_jobs_checkpoint_list(&state, &job)
                }
                JobsCheckpointCommand::Resume { state, job, json } => {
                    cmd_jobs_checkpoint_resume(&state, &job, json)
                }
            },
            JobsCommand::Dlq { state } => cmd_jobs_dlq(&state),
            JobsCommand::Explain { state, job } => {
                let report = jobs_explain_cmd::run_jobs_explain(&state, &job)?;
                let payload = serde_json::json!({
                    "job_id": report.job_id,
                    "operational_position": report.operational_position,
                    "headline": report.headline,
                    "operator_facts": {
                        "task": report.operator_facts.task,
                        "status": report.operator_facts.status,
                        "attempts": report.operator_facts.attempts,
                        "max_retries": report.operator_facts.max_retries,
                        "budget_usd": report.operator_facts.budget_usd,
                        "effect_summary": report.operator_facts.effect_summary,
                        "lease_owner": report.operator_facts.lease_owner,
                        "lease_expires_ms": report.operator_facts.lease_expires_ms,
                        "next_run_ms": report.operator_facts.next_run_ms,
                        "failure_kind": report.operator_facts.failure_kind,
                        "failure_fingerprint": report.operator_facts.failure_fingerprint,
                        "approval_id": report.operator_facts.approval_id,
                        "approval_expires_ms": report.operator_facts.approval_expires_ms,
                        "approval_reason": report.operator_facts.approval_reason,
                        "replay_key": report.operator_facts.replay_key,
                        "idempotency_key": report.operator_facts.idempotency_key,
                    },
                    "transitions": report.transitions.iter().map(|t| serde_json::json!({
                        "audit_event_id": t.audit_event_id,
                        "event_kind": t.event_kind,
                        "status_before": t.status_before,
                        "status_after": t.status_after,
                        "actor": t.actor,
                        "reason": t.reason,
                        "created_at_ms": t.created_at_ms,
                    })).collect::<Vec<_>>(),
                    "loop_usage": report.loop_usage.as_ref().map(|u| serde_json::json!({
                        "steps": u.steps,
                        "wall_ms": u.wall_ms,
                        "spend_usd": u.spend_usd,
                        "tool_calls": u.tool_calls,
                    })),
                    "suggested_next_steps": report.suggested_next_steps,
                    "sources": report.sources,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
                Ok(0)
            }
        },
        Some(Command::Bench { command }) => match command {
            BenchCommand::Compare {
                target,
                session,
                json,
            } => bench_cmd::run_compare(&target, &session, json),
        },
        Some(Command::Contract { command }) => match command {
            ContractCommand::List { json, class, kind } => {
                contract_cmd::run_list(json, class.as_deref(), kind.as_deref())
            }
            ContractCommand::App { file, out, diff: Some(base) } if out.is_none() => {
                contract_cmd::run_app_contract_diff(file.as_deref(), &base)
            }
            ContractCommand::App { diff: Some(_), .. } => {
                anyhow::bail!("`--diff` reports changes and writes no contract; leave out `--out`")
            }
            ContractCommand::App { file, out, diff: None } => {
                contract_cmd::run_app_contract(file.as_deref(), out.as_deref())
            }
            ContractCommand::Openapi { file, out } => {
                contract_cmd::run_openapi(file.as_deref(), out.as_deref())
            }
            ContractCommand::Ai { file, out } => {
                contract_cmd::run_corvid_ai(file.as_deref(), out.as_deref())
            }
            ContractCommand::TsClient { file, out } => {
                contract_cmd::run_ts_client(file.as_deref(), &out)
            }
            ContractCommand::RegenDoc { output } => contract_cmd::run_regen_doc(&output),
        },
        Some(Command::Generate { command }) => match command {
            GenerateCommand::Sdk {
                file,
                language,
                framework,
                out,
            } => contract_cmd::run_generate_sdk(
                file.as_deref(),
                &language,
                framework.as_deref(),
                &out,
            ),
            GenerateCommand::Frontend {
                file,
                framework,
                out,
            } => contract_cmd::run_generate_frontend(file.as_deref(), &framework, &out),
        },
        Some(Command::Connectors { command }) => cmd_connectors(command),
        Some(Command::Auth { command }) => cmd_auth(command),
        Some(Command::Approvals { command }) => cmd_approvals(command),
        Some(Command::App { command }) => match command {
            AppCommand::BootSummary { file } => {
                crate::app_cmd::run_boot_summary(&file).map(|_| 0)
            }
            AppCommand::AdversarialRefresh { file } => {
                crate::app_cmd::run_adversarial_refresh(&file).map(|_| 0)
            }
            AppCommand::PrDescribe { base, head } => {
                crate::app_cmd::run_pr_describe(&base, &head).map(|_| 0)
            }
        },
        Some(Command::ReviewQueue { command }) => match command {
            ReviewQueueCommand::List {
                records,
                rank,
                status,
                json,
            } => review_queue_cmd::run_list(
                &records,
                rank.as_deref(),
                status.as_deref(),
                json,
            ),
        },
        Some(Command::Ops { command }) => match command {
            OpsCommand::Show {
                envelope_file,
                pubkey,
            } => ops_cmd::run_ops_show(&envelope_file, &pubkey),
        },
        None => {
            println!("corvid - the AI-native language compiler");
            println!("Run `corvid --help` for usage.");
            Ok(0)
        }
    }
}

// ------------------------------------------------------------
// Commands
// ------------------------------------------------------------

/// Slice 33Q17b — compose the final `host:port` listen address from
/// `corvid serve`'s three address controls. Precedence: `--host` and
/// `--port` each override the corresponding half of `--listen` if
/// supplied. Falls back to `127.0.0.1:8080` if `--listen` is
/// malformed (no `:` separator).
///
/// Exposed for testing and so future serve UX work has a single
/// composition point.
pub(crate) fn compose_serve_listen(
    listen: &str,
    host: Option<&str>,
    port: Option<u16>,
) -> String {
    let (default_host, default_port) = match listen.rsplit_once(':') {
        Some((h, p)) => (h.to_string(), p.to_string()),
        None => ("127.0.0.1".to_string(), "8080".to_string()),
    };
    let final_host = host.map(|s| s.to_string()).unwrap_or(default_host);
    let final_port = port
        .map(|p| p.to_string())
        .unwrap_or(default_port);
    format!("{final_host}:{final_port}")
}

#[cfg(test)]
mod serve_listen_composition_tests {
    use super::compose_serve_listen;

    /// Slice 33Q17b — no overrides means the default `--listen`
    /// value wins (the pre-33Q17b behavior preserved).
    #[test]
    fn no_overrides_returns_listen_default() {
        assert_eq!(
            compose_serve_listen("127.0.0.1:8080", None, None),
            "127.0.0.1:8080"
        );
        assert_eq!(
            compose_serve_listen("0.0.0.0:9000", None, None),
            "0.0.0.0:9000"
        );
    }

    /// Slice 33Q17b — `--port 8081` overrides just the port half,
    /// inherits the host from `--listen`'s default.
    #[test]
    fn port_override_keeps_host_from_listen() {
        assert_eq!(
            compose_serve_listen("127.0.0.1:8080", None, Some(8081)),
            "127.0.0.1:8081"
        );
        assert_eq!(
            compose_serve_listen("0.0.0.0:8080", None, Some(443)),
            "0.0.0.0:443"
        );
    }

    /// Slice 33Q17b — `--host 0.0.0.0` overrides just the host half.
    #[test]
    fn host_override_keeps_port_from_listen() {
        assert_eq!(
            compose_serve_listen("127.0.0.1:8080", Some("0.0.0.0"), None),
            "0.0.0.0:8080"
        );
    }

    /// Slice 33Q17b — both overrides supplied → both come from
    /// the overrides, `--listen` is fully ignored.
    #[test]
    fn both_overrides_supersede_listen_entirely() {
        assert_eq!(
            compose_serve_listen("127.0.0.1:8080", Some("10.0.0.5"), Some(9090)),
            "10.0.0.5:9090"
        );
    }

    /// Slice 33Q17b — IPv6 listen value with bracketed host:
    /// rsplit_once on `:` picks up the last colon (the port), so the
    /// host carries the brackets through. Acceptable for v1.0 since
    /// the upstream `cmd_serve` parses the same shape; record the
    /// behavior so a future regression is caught.
    #[test]
    fn ipv6_listen_default_round_trips_with_no_overrides() {
        assert_eq!(
            compose_serve_listen("[::1]:8080", None, None),
            "[::1]:8080"
        );
    }
}
