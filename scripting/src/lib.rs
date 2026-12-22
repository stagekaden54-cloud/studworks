//! Sandboxed Luau runtime integration for Studworks.
//!
//! Each runtime owns one Luau VM. Engine APIs are intentionally not exposed here;
//! they should be registered later through narrow, permission-checked bindings.

use std::error::Error;
use std::fmt;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc, Mutex,
};

use mlua::{Error as LuaError, Lua, MultiValue, VmState};

/// Resource limits applied to one script runtime.
#[derive(Clone, Debug)]
pub struct RuntimeConfig {
    /// Maximum memory available to this VM, in bytes.
    pub max_memory_bytes: usize,
    /// Maximum source size accepted by execute(), in bytes.
    pub max_source_bytes: usize,
    /// Maximum Luau interrupt callbacks allowed during one execute() call.
    ///
    /// This is a VM-safepoint budget, not a precise wall-clock timeout or
    /// instruction count. It is intended to stop runaway loops cooperatively.
    pub max_interrupts_per_execution: u64,
}

impl Default for RuntimeConfig {
    fn default() -> Self {
        Self {
            max_memory_bytes: 16 * 1024 * 1024,
            max_source_bytes: 256 * 1024,
            max_interrupts_per_execution: 10_000,
        }
    }
}

/// An error returned while creating or executing a script runtime.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ScriptError {
    message: String,
}

impl ScriptError {
    fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for ScriptError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(&self.message)
    }
}

impl Error for ScriptError {}

/// Output captured from a single script execution.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct ExecutionOutput {
    /// Lines written through the runtime's print() function.
    pub logs: Vec<String>,
}

/// A restricted Luau VM with memory and execution-work limits.
pub struct ScriptRuntime {
    lua: Lua,
    config: RuntimeConfig,
    logs: Arc<Mutex<Vec<String>>>,
    interrupt_count: Arc<AtomicU64>,
}

impl ScriptRuntime {
    /// Create a runtime with the supplied resource limits.
    pub fn new(config: RuntimeConfig) -> Result<Self, ScriptError> {
        if config.max_memory_bytes == 0
            || config.max_source_bytes == 0
            || config.max_interrupts_per_execution == 0
        {
            return Err(ScriptError::new(
                "runtime limits must all be greater than zero",
            ));
        }

        // Luau's safe VM does not expose native C module loading. The Luau
        // sandbox below additionally freezes shared libraries and built-ins.
        let lua = Lua::new();
        lua.set_memory_limit(config.max_memory_bytes)
            .map_err(|error| ScriptError::new(error.to_string()))?;

        let logs = Arc::new(Mutex::new(Vec::new()));
        let log_sink = Arc::clone(&logs);
        let print = lua
            .create_function(move |_, values: MultiValue| {
                let line = values
                    .into_iter()
                    .map(|value| format!("{value:?}"))
                    .collect::<Vec<_>>()
                    .join("\t");

                if let Ok(mut captured) = log_sink.lock() {
                    captured.push(line);
                }
                Ok(())
            })
            .map_err(|error| ScriptError::new(error.to_string()))?;
        lua.globals()
            .set("print", print)
            .map_err(|error| ScriptError::new(error.to_string()))?;

        let interrupt_count = Arc::new(AtomicU64::new(0));
        let interrupt_counter = Arc::clone(&interrupt_count);
        let interrupt_limit = config.max_interrupts_per_execution;
        lua.set_interrupt(move |_| {
            let current = interrupt_counter.fetch_add(1, Ordering::Relaxed) + 1;
            if current > interrupt_limit {
                return Err(LuaError::RuntimeError(
                    "script execution-work limit exceeded".to_owned(),
                ));
            }
            Ok(VmState::Continue)
        });

        lua.sandbox(true)
            .map_err(|error| ScriptError::new(error.to_string()))?;

        Ok(Self {
            lua,
            config,
            logs,
            interrupt_count,
        })
    }

    /// Execute source code and return the print() output.
    ///
    /// Scripts run in the VM's sandboxed environment. The source-size limit is
    /// checked before compilation; VM memory and interrupt limits apply while
    /// compiling and executing.
    pub fn execute(
        &self,
        chunk_name: &str,
        source: &str,
    ) -> Result<ExecutionOutput, ScriptError> {
        if source.len() > self.config.max_source_bytes {
            return Err(ScriptError::new("script source exceeds the configured size limit"));
        }

        self.interrupt_count.store(0, Ordering::Relaxed);
        self.logs
            .lock()
            .map_err(|_| ScriptError::new("script log buffer is unavailable"))?
            .clear();

        self.lua
            .load(source)
            .set_name(chunk_name)
            .exec()
            .map_err(|error| ScriptError::new(error.to_string()))?;

        let logs = self
            .logs
            .lock()
            .map_err(|_| ScriptError::new("script log buffer is unavailable"))?
            .clone();

        Ok(ExecutionOutput { logs })
    }

    /// Return the current VM memory usage in bytes.
    pub fn used_memory_bytes(&self) -> usize {
        self.lua.used_memory()
    }
}

#[cfg(test)]
mod tests {
    use super::{RuntimeConfig, ScriptRuntime};

    #[test]
    fn executes_luau_and_captures_print_output() {
        let runtime = ScriptRuntime::new(RuntimeConfig::default()).unwrap();

        let output = runtime
            .execute("basic_test", "print('Studworks Luau ready')")
            .unwrap();

        assert_eq!(output.logs.len(), 1);
        assert!(output.logs[0].contains("Studworks Luau ready"));
    }

    #[test]
    fn reports_syntax_and_runtime_errors() {
        let runtime = ScriptRuntime::new(RuntimeConfig::default()).unwrap();

        assert!(runtime.execute("syntax_error", "local =").is_err());
        assert!(runtime
            .execute("runtime_error", "error('expected test error')")
            .is_err());
    }

    #[test]
    fn rejects_oversized_source_before_execution() {
        let config = RuntimeConfig {
            max_source_bytes: 4,
            ..RuntimeConfig::default()
        };
        let runtime = ScriptRuntime::new(config).unwrap();

        assert!(runtime.execute("too_large", "print('too long')").is_err());
    }

    #[test]
    fn stops_runaway_luau_loops() {
        let config = RuntimeConfig {
            max_interrupts_per_execution: 100,
            ..RuntimeConfig::default()
        };
        let runtime = ScriptRuntime::new(config).unwrap();

        assert!(runtime.execute("runaway", "while true do end").is_err());
    }
}
