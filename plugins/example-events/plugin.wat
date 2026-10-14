;; ABI v1: snapshots copiados, sem referências a memória mutável do servidor.
(module
  (import "aetheris" "subscribe_event" (func $subscribe (param i32 i32) (result i32)))
  (import "aetheris" "event_len" (func $len (result i32)))
  (import "aetheris" "event_read" (func $read (param i32 i32) (result i32)))
  (import "aetheris" "event_cancelled" (func $cancelled (result i32)))
  (memory (export "memory") 1)
  (data (i32.const 0) "bloquear:")
  (func (export "on_load"))
  (func (export "on_enable")
    i32.const 1 i32.const 0 call $subscribe i32.const 0 i32.ne if unreachable end
    i32.const 2 i32.const 0 call $subscribe i32.const 0 i32.ne if unreachable end
    i32.const 3 i32.const 0 call $subscribe i32.const 0 i32.ne if unreachable end)
  (func (export "on_event") (param $kind i32) (param $player i64) (result i32)
    (local $size i32) (local $index i32) (local $x i32) (local $z i32)
    ;; Handle é opaco; zero indica violação do contrato de dispatch.
    local.get $player i64.eqz if unreachable end
    call $cancelled i32.const 1 i32.eq if i32.const 0 return end
    call $len local.set $size
    i32.const 512 i32.const 256 call $read local.get $size i32.ne if unreachable end
    local.get $kind i32.const 1 i32.eq
    if
      local.get $size i32.const 9 i32.lt_u if i32.const 0 return end
      (loop $prefix
        local.get $index i32.load8_u
        local.get $index i32.const 512 i32.add i32.load8_u
        i32.ne if i32.const 0 return end
        local.get $index i32.const 1 i32.add local.tee $index
        i32.const 9 i32.lt_u br_if $prefix)
      i32.const 1 return
    end
    ;; Proteção x/z entre -2 e 2; y e ID já foram validados pelo owner.
    i32.const 512 i32.load local.set $x
    i32.const 520 i32.load local.set $z
    local.get $x i32.const -2 i32.ge_s
    local.get $x i32.const 2 i32.le_s i32.and
    local.get $z i32.const -2 i32.ge_s i32.and
    local.get $z i32.const 2 i32.le_s i32.and)
  (func (export "on_disable"))
  (func (export "on_unload"))
  (func (export "on_error"))
)
