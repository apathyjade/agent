fn main() {
    // 测试二进制的 comctl32 v6 清单由 Tauri 的 `resource.lib` 提供：
    // `tauri_build::build()` 会把带 common-controls 依赖的清单编进
    // `OUT_DIR/resource.lib` 并链进所有 target（含 test）。
    // 这里曾额外用 `/MANIFESTINPUT:tests.manifest` 再嵌一份，导致
    // `CVT1100: duplicate resource. type:MANIFEST` + `LNK1123`。
    tauri_build::build()
}
