# 实机验证脚本

## 牛马专用：`accept-rs.py`

由协调者运行。在仓库根构建和验收：

```
cargo build --release -p niuma
python tools/verify/accept-rs.py [伸缩次数，默认 6]
```

依赖：`pip install dxcam opencv-python-headless pillow numpy`。

脚本自己启动 `target/release/niuma.exe`，用进程号找窗口（不按标题），结束或出错时只停自己启动的进程。
APPDATA 指向临时目录，里面的 `settings.json` 抄自真实设置文件（没有就只写位置），PanelLeft / MiniLeft = 700、
PanelTop = 140、MiniTop = 444；两种视图共用同一个底边锚点，避免迷你起跑时完整窗口的上沿落到屏幕外。
跑完删掉临时目录，真实设置文件不会被写。起始视图从窗口区域读，迷你和面板都能起跑。
点击是发给窗口的消息，不动真鼠标。不保存截图，只读检查要用的像素区域。

验收期间，在本次 widget 正下方放一个与完整窗口矩形等大的纯黑背景窗，透明边距和被裁掉的区域因此不会露出
桌面或别的应用。它不激活、不进任务栏，固定使用黑色画刷（不依赖系统主题颜色），由自己的线程创建和泵消息；
正常结束、验收失败或异常退出都会由该线程销毁，同时释放抓帧资源。其他进程的 widget 不受控制。

顺序：静置 15s 量内存（不碰）→ 交替点「迷你悬窗」/「展开」N 次，每次抓 0.9s 的帧 → 迷你视图下数彩边 →
静置 15s 再量内存（伸缩后）→ 量 10s 静置 CPU。最后一行汇总每项结论和数字。

| 检查 | 怎么量 | 通过标准 |
|---|---|---|
| view | 每次伸缩后窗口区域高度和最后一帧高度 | 每次都停在另一个视图 |
| bottom | 底边上 3 DIP 到下 6 DIP 的条带（去掉「迷你悬窗」按钮经过的列），相邻帧逐像素差 | 最大差 ≤ 8（两视图底色 FAF8F7 / F7F6F3 渐变每帧只变 1–3；底边挪 1 px 就是上百） |
| monotonic | 顶边 = 关闭图标（深色，两视图同位）的顶行，按静止帧校准 | 高度没有回退超过 1 物理像素，没有一帧找不到图标 |
| curve | 运动中的帧对 power3.inOut（0.5s）拟合，延迟自由 | 最大偏差 ≤ 1.5 DIP |
| frames | 运动段相邻帧的呈现间隔 ÷ 刷新周期，减去其间合成的帧数；或预期位移 > 1 物理像素时，新合成帧高度未变 | dropped = 0，capture skipped = 0 |
| cleartype | GDI 实截迷你视图倒计时和百分比（12–12.5px 灰字，避开彩色状态块），数彩边像素 | ≥ 20（灰阶是 0，ClearType 约 300） |
| 内存 | 专用工作集 / 私有内存，不碰和伸缩后两种状态 | 只记录 |
| 静置 CPU | 10s 内进程 CPU 时间 | 只记录（达标线在 19 定） |

曲线（curve）和丢帧（frames）受机器负载影响。机器忙时会偶发不过，安静时重跑。

退出码：0 全过；1 有一项失败；2 无失败但有一项量不了（包括抓帧或初始化异常）。
DXGI 的 `AccumulatedFrames > 1` 表示采集漏看了中间合成帧，单独报告为 `capture skipped`，frames 记 SKIP，
不会当成 widget 已经通过。零运动样本的曲线偏差记 inf，不能被 NaN 混进最大值而误过。

抓帧用 DXGI 桌面复制，帧时间是桌面的呈现时间（QPC），所以 curve 和 frames 只在它可用时判定。3s 内拿不到
DXGI 帧时（显示器熄屏或会话锁定，脚本会说是哪种）改用 GDI BitBlt：bottom、monotonic 照常判，curve 和 frames
记 SKIP，逐次输出里的 `fit dev` 是按抓取时间算的，只作参考。若运行中 DXGI 停止、未抓到运动结束后的帧，
也会从当前实际视图改走 GDI，curve 和 frames 记 SKIP。等待首帧、清空旧帧和每次采样都有时间上限。
鼠标独立更新（AccumulatedFrames = 0）不当成桌面呈现帧。曲线拟合的自由延迟搜索步长为 0.01ms，
时长仍为 0.5s，偏差门槛仍为 1.5 DIP。HDR 开着时颜色会被映射，所以只比深浅和帧间差分。

脚本回归检查（包括临时背景窗异常清理；会短暂创建自己的窗口）：

```
python tools/verify/test_accept_rs.py
```

## 牛马专用：`packed.py`

由协调者在 `sh tools/build.sh` 之后运行，验打包版的第一次运行：

```sh
python tools/verify/packed.py target/dist/niuma-packed.exe target/dist/release/niuma.exe
```

脚本在临时目录里用临时 APPDATA 和唯一实例后缀真跑三次，只停自己启动的进程，跑完删掉临时目录：

| 检查 | 通过标准 |
|---|---|
| 首次运行 | 打包版原地变成第二个参数那个程序，逐字节相同；带空格的启动参数原样传到；旁边不留 `.new`、`.old` |
| 文件损坏 | 弹出提示框，文件夹里什么都没变 |
| 文件夹不能写入 | 同上。脚本给临时文件夹加一条拒绝写入的权限，验完撤掉 |

提示框不用人点，脚本看到它就结束进程。任一项不过以断言失败退出。

通用冒烟脚本 `smoke.py` 在 widget-kit 里（`widget-kit/tools/verify/smoke.py`）。

## 通用小工具

| 脚本 | 用途 |
|---|---|
| `cleartype-check.py a.png x0 y0 x1 y1` | 统计区域内 ClearType 彩边像素数：0 = 灰阶，几百 = ClearType |
| `mem.ps1 -ProcId <pid>` | 专用工作集 / 私有内存 / 工作集（MB），任何进程都能用 |
