# Baseline audit — 2026-12-04

```
rustc 1.97.0 (2d8144b78 2026-07-07)
cargo 1.97.0 (c980f4866 2026-06-30)
Linux 6.18.44-fc-v1252 x86_64
CPU: Intel(R) Xeon(R) Processor @ 2.30GHz (4 core)
```

## cargo check --workspace
```
    Checking counter v0.1.0 (/home/user/nusa/examples/counter)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 28.90s
```

## cargo test --workspace
```
     Running unittests src/main.rs (target/debug/deps/counter-26a0cbddca5f639f)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa-b846aa14f5cbf5b7)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running tests/view.rs (target/debug/deps/view-77354be628c034d2)
test result: ok. 4 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/nusa-1f05cbc14d1a583c)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_core-6b3f6fa6ad719512)
test result: ok. 16 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.18s
     Running unittests src/lib.rs (target/debug/deps/nusa_macros-d9bcfb21887d5cf8)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_native-cbf2c1366a8e9fd3)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/lib.rs (target/debug/deps/nusa_web-6bc1c9a9dba33f44)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/showcase-1782f7114c20c7fd)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
     Running unittests src/main.rs (target/debug/deps/todo-d3fed608630880ed)
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa
test result: ok. 2 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.80s
   Doc-tests nusa_core
test result: ok. 6 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.41s
   Doc-tests nusa_macros
test result: ok. 0 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa_native
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
   Doc-tests nusa_web
test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
```

## Cross-target checks
```
wasm32-unknown-unknown       OK
x86_64-pc-windows-gnu        OK
aarch64-linux-android        GAGAL
aarch64-linux-android (tanpa http) OK
```
