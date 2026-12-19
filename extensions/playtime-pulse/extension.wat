;; Playtime Pulse — sample Nexora UI extension.
;; ABI v1: the host calls nexora_alloc(len), copies input JSON, then calls nexora_run(ptr, len).
;; The guest returns JSON by calling the host import `nexora_emit(ptr, len)`.
(module
  (import "env" "nexora_emit" (func $emit (param i32 i32)))
  (import "env" "nexora_library_count" (func $library_count (result i32)))

  (memory (export "memory") 1)
  (global $bump (mut i32) (i32.const 1024))

  ;; Bump allocator. The host memory limiter caps the module at its manifest limit.
  (func (export "nexora_alloc") (param $len i32) (result i32)
    (local $ptr i32)
    (local.set $ptr (global.get $bump))
    (global.set $bump (i32.mul (i32.div_s (i32.add (i32.add (local.get $ptr) (local.get $len)) (i32.const 7)) (i32.const 8)) (i32.const 8)))
    (local.get $ptr))

  ;; Both JSON payloads are 76 bytes.
  (data (i32.const 16) "{\"widget\":\"playtime-pulse\",\"headline\":\"Library online\",\"libraryLinked\":true}")
  (data (i32.const 128) "{\"widget\":\"playtime-pulse\",\"headline\":\"Library empty\",\"libraryLinked\":false}")

  (func (export "nexora_run") (param $in_ptr i32) (param $in_len i32) (result i32)
    (if (i32.gt_s (call $library_count) (i32.const 0))
      (then (call $emit (i32.const 16) (i32.const 76)))
      (else (call $emit (i32.const 128) (i32.const 76))))
    (i32.const 0)))
