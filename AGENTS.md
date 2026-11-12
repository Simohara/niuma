# 牛马鼓励器

Windows 桌面置顶小组件，Rust + windows-rs。框架 widget-kit 以 submodule 放在 `widget-kit/`（`kit` crate 在 `widget-kit/kit`）。

- 牛马模块从 `niuma/src/lib.rs` 读起，窗口适配在 `niuma/src/adapter.rs`。构建、发布与体积见 `docs/开发手册.md`；kit 接口见 `widget-kit/docs/开发手册.md`。
- 使用说明 `docs/使用说明.md`（`README.md` 是中文介绍，另有 `README.en.md`、`README.ja.md`）；规格 `docs/规格-Rust重写.md`、`docs/规格-渲染与出帧.md`、`docs/设计-节假日与排班.md`；验收记录 `docs/验收-Rust版.md`；三语文案 `docs/文案-三语.md`。
- 命令在仓库根执行。提交前跑 `sh tools/check.sh`。
- 正式构建用 `sh tools/build.sh`，两个 exe 放到仓库根，其中 `niuma.exe` 是打包形态（`tools/pack.py` + `bootstrap/`，首次运行原地还原；改了打包格式后跑 `python tools/pack.py --fixture` 和 `python tools/verify/packed.py`）。写入因占用失败时报告，不结束用户进程。
- `accept-rs.py` 由协调者运行，说明见 `tools/verify/README.md`。
- 改界面文字后跑 `python tools/subset-fonts.py`；配置在 `niuma/fonts.toml`。
- 原型先行：`spike/proto-*/`。私有测试通过 `#[path]` 编入 `widget-kit/kit/src/renderer.rs`、`shell.rs`；改它们的文件结构时同步 `niuma/src/main.rs`。
- 改框架：在 `widget-kit/` 里提交并推送，再在本仓库提交 submodule 指针。
