//! launch 模块集成测试入口（`cargo test --test launch`）。

mod adapter_cases;
mod cmdline_snapshot;
mod command_builder_cases;
mod diagnosis_window_cases;
mod diagnosis_wiring_cases;
mod exit_cases;
mod external_kill_cases;
mod graphics_backend_cases;
mod mod_loader_cases;
mod natives_args_cases;
mod natives_cases;
mod natives_dry_run_cases;
mod offline_placeholders;
mod pipeline_cases;
mod prelude;
mod process_fixtures;
mod process_smoke;
mod proxy_redaction_cases;
mod pump_buffer;
mod session_events;
mod sink_cases;
mod tree_kill_cases;
mod watchdog_cases;
