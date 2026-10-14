;; ABI v1: texto UTF-8 em memória linear, sem acesso a ponteiros do motor.
(module
  (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
  (import "aetheris" "register_command" (func $command (param i32 i32) (result i32)))
  (import "aetheris" "subscribe_tick" (func $tick (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "Olá do plugin WASM brasileiro!      ")
  (data (i32.const 128) "ola")
  (func (export "on_load"))
  (func (export "on_enable")
    i32.const 128 i32.const 3 call $command i32.const 0 i32.lt_s if unreachable end
    call $tick i32.const 0 i32.ne if unreachable end)
  (func (export "on_tick") (param i64))
  (func (export "on_command") (param i32)
    i32.const 0 i32.const 37 call $log drop)
  (func (export "on_disable"))
  (func (export "on_unload"))
  (func (export "on_error"))
)
