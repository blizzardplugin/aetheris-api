;; A autorização é feita pelo host antes de executar on_command, inclusive pelos aliases.
(module
  (import "aetheris" "register_command" (func $register (param i32 i32) (result i32)))
  (import "aetheris" "log" (func $log (param i32 i32) (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "securehello")
  (data (i32.const 32) "publichello")
  (data (i32.const 64) "consolehello")
  (data (i32.const 128) "permission-ok")
  (data (i32.const 160) "public-ok")
  (data (i32.const 192) "console-ok")
  (func (export "on_load"))
  (func (export "on_enable")
    i32.const 0 i32.const 11 call $register drop
    i32.const 32 i32.const 11 call $register drop
    i32.const 64 i32.const 12 call $register drop)
  (func (export "on_disable"))
  (func (export "on_unload"))
  (func (export "on_error"))
  (func (export "on_command") (param $id i32)
    local.get $id i32.eqz
    if i32.const 128 i32.const 13 call $log drop
    else local.get $id i32.const 1 i32.eq
      if i32.const 160 i32.const 9 call $log drop
      else i32.const 192 i32.const 10 call $log drop end
    end)
)
