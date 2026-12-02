# YnMotorCtrl_01 项目总结

> 本文根据当前源码快照整理，重点说明项目做什么、已经做到什么程度，以及后续还需要补哪些能力。

## 1. 项目定位

`YnMotorCtrl_01` 是一个基于 **Qt 6.10 + QML/FluentUI** 的电机控制器上位机程序，运行在 PC 端，通过串口与下位机通信。

它目前已经打通了：

- 串口设备扫描、波特率选择和连接管理；
- 自定义帧协议的收发、CRC 校验、心跳和链路在线检测；
- 下位机日志的接收、着色、暂停、清空和时间戳显示；
- UVW 三相电流、Id/Iq 电流、Vd/Vq 电压三组采样数据的接收与实时波形展示；
- 深色主题、视频背景、左侧导航等桌面端界面。

需要明确的是：**“控制”页面目前仍是 UI 占位，启动/停止按钮没有真正向电机下发命令**。项目现阶段更接近一个“电机监控与调试上位机原型”，而不是完整的电机控制闭环。

## 2. 功能总览

| 页面 | 主要功能 | 当前状态 |
| --- | --- | --- |
| 设备 | 扫描串口、显示设备名称/描述/序列号、选择波特率、连接/断开 | 已接入真实后台 |
| 控制 | 目标转速滑块、启动/停止按钮 | 仅有界面，按钮只打印控制台日志 |
| 监控 | UVW 电流、Id/Iq、Vd/Vq 波形，开始/停止采样、缩放、平移、悬停读数、均值显示 | 已接入真实采样数据 |
| 日志 | 下位机日志显示、ANSI 颜色、暂停、清空、两种时间戳布局、字号缩放 | 已接入真实串口日志 |
| 设置 | 页面入口已存在 | 基本为空，尚未实现配置 |

## 3. 技术栈

- **界面**：Qt Quick / QML
- **桌面组件库**：FluentUI for QML
- **后台语言**：C/C++
- **构建系统**：CMake
- **Qt 模块**：Quick、SerialPort、Multimedia、PrintSupport
- **通信方式**：串口，默认 `115200-8-N-1`，无流控
- **协议栈**：项目内置的 `ynDataObject` 轻量二进制帧协议

## 4. 目录结构

```text
.
├── CMakeLists.txt                  # 顶层构建配置
├── main.cpp                        # 程序入口，创建 AppRuntime 并暴露给 QML
├── Main.qml                        # 主窗口、导航、页面 Loader、视频背景
├── assets/                         # Logo 和背景视频
├── pages/
│   ├── DevicePage.qml              # 设备扫描与连接
│   ├── ControlPage.qml             # 电机控制占位页
│   ├── MonitorPage.qml             # 实时波形监控
│   ├── LogPage.qml                 # 串口日志查看器
│   └── SettingsPage.qml            # 设置占位页
├── ui_components/
│   ├── DeviceScanList/             # 串口设备列表
│   ├── NavigationBar/              # 左侧图标导航
│   └── VideoWallpaper/             # 静音循环视频背景
├── cpp_interface/
│   ├── AppRuntime/                 # 串口、采样、日志、QML 属性桥接
│   └── SerialProtocol/             # ynDataObject 协议栈及工具模块
└── 开发记录/
    ├── 开发记录.md                 # Qt/FluentUI 环境搭建记录
    └── 串口协议.md                 # 自定义串口协议设计说明
```

## 5. 整体架构

程序采用“QML 前端 + C++ 常驻运行时”的结构。页面切换时 `AppRuntime` 不会销毁，因此串口连接、日志缓存和采样数据可以跨页面保留。

```mermaid
flowchart LR
    UI[QML 页面] -->|属性 / 信号| RT[AppRuntime]
    RT -->|QSerialPort| HW[串口设备]
    HW -->|原始字节| RT
    RT --> SP[SerialProtocolService]
    SP --> PROTO[ynDataObject 协议栈]

    PROTO -->|pipe0 日志流| LOG[LogModel]
    LOG -->|lineReady| LOGB[日志页]

    PROTO -->|pipe3 UVW| B3[pipe3.bin]
    PROTO -->|pipe4 Id/Iq| B4[pipe4.bin]
    PROTO -->|pipe5 Vd/Vq| B5[pipe5.bin]

    B3 --> R3[50ms 定时读取/解析]
    B4 --> R4[50ms 定时读取/解析]
    B5 --> R5[50ms 定时读取/解析]

    R3 --> SERIES[内存波形序列]
    R4 --> SERIES
    R5 --> SERIES
    SERIES -->|samplesChanged| MON[监控页]
```

核心数据流如下：

1. `QSerialPort::readyRead` 读空串口缓冲区。
2. 原始字节送入 `SerialProtocolService::feed()`。
3. `ynDataObject` 负责找帧头、校验 CRC、按 pipe 分发。
4. `pipe0` 的负载按换行符重组为 UTF-8 日志行，进入 `LogModel`。
5. `pipe3/4/5` 的负载在采样开启时写入二进制文件。
6. 后台每 50ms 增量读取这些文件，解析为数值序列并通过 Qt 属性通知 QML。
7. 监控页用 `Canvas` 绘制波形，并完成自动量程、缩放、平移和悬停读数。

## 6. 串口协议概述

### 6.1 帧格式

协议使用固定最大 64 字节的数据包，包头 6 字节，最大负载 58 字节。

| 偏移 | 字段 | 说明 |
| --- | --- | --- |
| 0 | `flag_header` | 固定 `0xAA` |
| 1 | `pipe_id` | 低 4 位为用户管道 ID，高 4 位用于特殊功能 |
| 2 | `payLoadLen` | 负载长度，最大 58 字节 |
| 3 | `payLoadCrc` | 负载 CRC8 |
| 4 | `crc` | 包头 CRC8，覆盖第 1~3 字节 |
| 5 | `flag_tail` | 固定 `0x55` |

CRC8 参数为多项式 `0x07`、初值 `0x00`、输入/输出不反转、无最终异或。

### 6.2 当前上位机使用的管道

| pipe | 方向 | 应答 | 数据内容 | 解析方式 |
| --- | --- | --- | --- | --- |
| 0 | 接收 | 否 | 下位机日志字节流 | 按 `\n` 重组为 UTF-8 日志行 |
| 3 | 接收 | 否 | U/V/W 三相电流 | 每组 6 字节，三个小端 `int16` ADC |
| 4 | 接收 | 否 | Id/Iq 电流 | 每组 8 字节，两个小端 `float32`，单位 A |
| 5 | 接收 | 否 | Vd/Vq 电压 | 每组 8 字节，两个小端 `float32`，单位 V |

`pipe3` 的 ADC 值会按 `3.3 / 4096 / (0.02 * 6.0)` 转换为电流值。

### 6.3 心跳与超时

- 协议栈每 10ms 推进一次 tick；
- 约 500ms 未收到任何数据时主动发送心跳请求；
- 收到请求后自动回复心跳；
- 最近有效帧超过约 700ms 未到达时判定链路断开；
- 需要应答的管道约 200ms 未收到应答会触发超时回调；
- 半包超过约 50ms 没有后续字节时丢弃并重新找帧头。

当前上位机只注册了接收管道，业务上还没有用于发送电机控制指令的 TX 管道。

## 7. 核心模块说明

### 7.1 `AppRuntime`

`AppRuntime` 是整个后台的入口和 QML 桥接层，负责：

- 持有 `QSerialPort`、`SerialProtocolService`、`LogModel`；
- 每秒扫描一次串口，并把设备列表暴露给 QML；
- 连接/断开串口，维护当前端口名和波特率；
- 每 200ms 轮询协议链路状态；
- 管理 `pipe3.bin`、`pipe4.bin`、`pipe5.bin` 的创建、写入、读取和停止；
- 把 UVW、Id/Iq、Vd/Vq 序列和统计值暴露给监控页；
- 通过全局鼠标事件帮助日志页取消文本选中。

### 7.2 `SerialProtocolService`

这是 `ynDataObject` 协议栈的 Qt 薄封装：

- 使用 4KB 静态内存池，不依赖动态堆分配；
- 通过 10ms 定时器推进协议超时、心跳和发送队列；
- 注册 `pipe0/3/4/5` 四个接收管道；
- 把 `pipe0` 的字节流按行重组；
- 把 `pipe3/4/5` 的原始负载通过信号转发给采样模块。

### 7.3 `LogModel`

日志模型缓存最近 5000 行，支持：

- 解析 ANSI SGR 颜色（30~37，支持普通、bold/bright、dim）；
- 生成“时间戳 + 正文”的组合 HTML 和分离 HTML；
- 暂停时直接丢弃新日志；
- 页面重建后从缓存恢复日志；
- 清空缓存并通知 QML。

日志页还支持：

- 组合时间戳 / 分离时间戳两种布局；
- 自动跟随最新日志；
- `Ctrl + 滚轮` 调整字号，范围 8~32；
- 暂停、清空、文本选择与复制。

### 7.4 监控页

监控页提供三个页签：

- `UVW 电流`
- `Id / Iq`
- `Vd / Vq`

主要能力包括：

- 开始/停止采样；
- 1000 点默认可视窗口；
- 自动量程；
- 鼠标悬停查看采样点数值；
- 滚轮缩放波形；
- 拖动和缩放底部范围条；
- 显示当前可视区域的通道均值、图例和数据点数量；
- 深色/浅色主题配色适配。

### 7.5 界面组件

- `Main.qml`：主窗口、左侧导航、页面 Loader、视频背景；
- `NavigationBar`：图标导航和选中状态；
- `DeviceScanList`：设备列表、波特率下拉框、连接/断开按钮；
- `VideoWallpaper`：静音循环播放 `background.mp4`，带可调黑色遮罩。

## 8. 当前完成度

| 能力 | 状态 | 说明 |
| --- | --- | --- |
| 串口发现与连接 | 已完成 | 支持动态扫描、选择波特率和断开 |
| 自定义串口协议 | 已完成基础能力 | 帧解析、CRC、心跳、链路状态、pipe 分发 |
| 日志接收与显示 | 已实现 | 支持 ANSI 颜色、暂停、清空、时间戳布局 |
| UVW 采样与波形 | 已实现 | 原始 ADC 转电流后实时展示 |
| Id/Iq、Vd/Vq 采样 | 已实现 | 按 float32 小端解析 |
| 电机启动/停止控制 | 未完成 | 控制页按钮目前只执行 `console.log` |
| 参数设置与持久化 | 未完成 | 设置页为空 |
| 下位机固件 | 不在本仓库 | 开发记录中描述了单片机侧设计 |
| 自动化测试 | 未发现 | 仓库中没有测试目录或测试目标 |

## 9. 构建与运行注意事项

### 9.1 环境要求

- CMake 3.16 及以上；
- Qt 6.10，包含 Quick、SerialPort、Multimedia、PrintSupport；
- FluentUI for QML 源码；
- 支持 Qt Quick 的桌面系统。

### 9.2 当前快照的缺失项

当前目录直接构建前需要先补齐以下内容：

1. **`FluentUI/` 目录缺失**
   - CMake 中有 `add_subdirectory(FluentUI)`；
   - `.gitignore` 已忽略该目录，说明它通常由开发者单独放入；
   - 可从 <https://github.com/zhuzichu520/FluentUI> 获取。

2. **`app_icon.rc` 缺失**
   - 顶层 CMake 把它列入了可执行文件源文件；
   - 如果不需要 Windows 图标资源，可以从 `CMakeLists.txt` 中移除该文件；
   - 如果需要，应补齐对应的 Windows 资源文件。

3. **`importedcontent/CMakeLists.txt` 不存在**
   - 顶层 CMake 对该目录做了存在性判断，不是强制依赖，不影响构建。

### 9.3 参考构建流程

补齐依赖后，可使用类似命令：

```bash
cmake -S . -B build -DCMAKE_PREFIX_PATH=/path/to/Qt/6.10.0/<toolchain>
cmake --build build --config Release
```

具体 Qt 路径需要根据操作系统和安装方式调整。

## 10. 已知限制与改进建议

### 优先级较高

1. **接通电机控制指令**
   - 在协议侧注册发送管道；
   - 给 `AppRuntime` 增加 `startMotor()`、`stopMotor()`、`setSpeed()` 等可调用接口；
   - 控制页按钮改为调用真实接口，并处理应答、超时和失败提示。

2. **完善设置页**
   - 增加波特率、主题、采样窗口、文件路径等配置；
   - 如有需要，增加配置持久化。

3. **处理采样文件的尾部不完整数据**
   - 当前按 6 字节或 8 字节整组遍历；
   - 如果文件末尾刚好写入半个数据组，继续按完整组读取会存在错帧或越界风险；
   - 建议保留未满一组的尾部字节，等待下一轮读取后再解析。

### 优先级中等

4. **限制波形历史内存**
   - 1000 点只是默认可视窗口，采样序列本身会持续增长；
   - 长时间高频率采样时内存会不断增加，建议使用环形缓冲或设定最大历史容量。

5. **增加设备连接错误反馈**
   - 当前串口打开失败主要输出到 `qDebug()`；
   - 建议把错误信息通过属性或信号显示到设备页。

6. **补充协议文档**
   - `开发记录/串口协议.md` 仍主要描述 `pipe0~pipe3`；
   - 代码已经使用 `pipe3/4/5` 分别传输 UVW、Id/Iq、Vd/Vq，建议同步更新文档。

7. **补充自动化测试**
   - 可优先覆盖 CRC/帧解析、日志 ANSI 解析、采样数据转换、采样文件增量读取等纯逻辑模块。

## 11. 关键源码索引

| 关注点 | 文件 |
| --- | --- |
| 程序入口 | `main.cpp` |
| 主窗口与页面路由 | `Main.qml` |
| 串口与采样后台 | `cpp_interface/AppRuntime/AppRuntime.h`、`AppRuntime.cpp` |
| 日志格式化与缓存 | `cpp_interface/AppRuntime/LogModel.h`、`LogModel.cpp` |
| 协议 Qt 封装 | `cpp_interface/SerialProtocol/SerialProtocolService.h`、`SerialProtocolService.cpp` |
| 协议核心 | `cpp_interface/SerialProtocol/ynDataObject/ynDataObject.c`、`ynDataObject.h` |
| 实时波形页 | `pages/MonitorPage.qml` |
| 设备连接页 | `pages/DevicePage.qml`、`ui_components/DeviceScanList/DeviceScanList.qml` |
| 日志页 | `pages/LogPage.qml` |
| 协议说明 | `开发记录/串口协议.md` |

## 12. 一句话结论

这是一个“已经打通串口通信、日志和电机波形监测，但尚未接通电机控制命令”的 Qt/QML 电机上位机原型；后续最值得优先补的是控制指令下发、设置持久化，以及采样/连接链路的健壮性。
