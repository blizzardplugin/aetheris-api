;; Exemplo opcional: mesma API e mesma verificação de permissão dos módulos oficiais.
(module
  (import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
  (import "aetheris" "dispatch_command" (func $dispatch (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "adminhealth")
  (data (i32.const 64) "doctor")
  (func (export "on_load"))
  (func (export "on_enable") i32.const 0 i32.const 11 call $register drop)
  (func (export "on_disable"))
  (func (export "on_unload"))
  (func (export "on_error"))
  (func (export "on_command") (param i32) i32.const 64 i32.const 6 call $dispatch drop)
)
