<!-- =============================================================================
EH3D-PHOENIX-CAD
Copyright (C) 2026 JuanenRac (Electro Hobby 3D) <electrohobby3d@gmail.com>
GPL-3.0-or-later - see LICENSE
============================================================================= -->

<p align="center">
  <img src="images/EH3D_PHOENIX_CAD_BANNER.svg" alt="EH3D-PHOENIX-CAD banner" width="100%">
</p>

# <img src="images/brand/icon-64.png" alt="" width="40" height="40" align="absmiddle"> EH3D-PHOENIX-CAD
<p align="center"><a href="README.md">🇺🇸 English</a> | <a href="README_spa.md">🇪🇸 Español</a> | <a href="README_fra.md">🇫🇷 Français</a> | <a href="README_ita.md">🇮🇹 Italiano</a> | <a href="README_deu.md">🇩🇪 Deutsch</a> | 🇨🇳 <b>中文</b> | <a href="README_jpn.md">🇯🇵 日本語</a> | <a href="README_por.md">🇵🇹 Português</a></p>

### EH3D-PHOENIX-CAD：计划作为专注于外壳、机箱和散热器设计的参数化机械 CAD。已有第一个外壳模型（以库的形式），并带有一个从未在屏幕上打开过的窗口，尚未在任何机器上运行。

<p align="center">
  <img src="https://img.shields.io/badge/License-GPL%203.0--or--later-blue.svg" alt="GPL 3.0 or later">
  <img src="https://img.shields.io/badge/Stack-Rust%20%2B%20Markdown%20%2B%20Python-blue.svg" alt="Rust, Markdown and Python">
  <img src="https://img.shields.io/badge/Languages-8-00E5FF.svg" alt="Languages">
  <img src="https://img.shields.io/badge/Tests-2411-2EA043.svg" alt="Tests">
  <img src="https://img.shields.io/badge/Version-0.2.7-0f6cbd.svg" alt="Version">
  <img src="https://img.shields.io/badge/Maturity-scaffolding-FFB020.svg" alt="Maturity">
</p>

---

**诚实性核对 - 今天真正能运行的内容：** 一个 Rust 库，带参数化外壳：整数纳米长度（有自己的范围）、面上的孔（圆孔、锥形沉孔、柱形沉孔、矩形孔和长圆孔）、圆角和倒角的边、可写成含单位的公式的参数（基于变量、常量和其他参数，精确分数，溢出受检）、会报告冲突并保持模型不变的结构化修改操作、电路板安装孔下方的立柱及用螺钉固定其上的盖子、保存在项目文件机械域中的外壳配方、OpenSCAD 风格的脚本，以及对电路板外形的装配检查。一个窗口（egui，用 `--features gui` 构建）显示模型树、每一项的属性、3D 视图和俯视图（可用鼠标拖动孔和立柱，并测量距离和角度；脚本、STEP 文件和适配报告可通过菜单写入文件，除非勾选相应复选框，否则绝不覆盖已有文件；报告菜单以八种语言的文本显示切割方案、孔表、零件间隙、位置、质量与质心以及草图的图纸），`check` 命令读取项目并打印其尺寸、装配情况和每一步的状态；窗口的逻辑无需屏幕即可测试。它有 2411 个自己的测试，在计算机上通过。它只在自己的测试生成的模型上试过；窗口从未在屏幕上打开过，也没有在机器上运行，写出的 STEP 文件只由本程序读回过，2D 草图（几何、约束、求解器和用于绘制与标注的窗口）保存在项目文件中，其封闭轮廓可作为配方的步骤从一个面拉伸或切入该面，但只在自己的测试生成的草图上试过，其窗口也尚未在屏幕上打开过，孔和立柱的阵列以及散热片（附带对静止空气放热量的简易估算，未与任何测量比较）已存在，但只在自己的测试生成的模型上试过，目录零件（按长度切割的型材、从库文件读取并放入模型的螺钉和角码，附带物料清单、切割清单以及按各材料密度计算的体积和质量；示例中的零件库是虚构的）也是如此，这些零件的简易装配（把一个零件沿一个轴相对另一个零件按间隙、对齐或堆叠放置，并用型材、角码和螺钉的精确形状检查哪些零件共享体积，允许螺钉穿过角码的孔；两个示例装配是虚构的）同样如此。模型的实体可写成 STL 文件（二进制或文本，闭合表面与精确体积核对；有些形状会被拒绝），俯视、正视和侧视可写成 DXF 和 SVG 图纸，通过“导出”菜单或 `export` 命令；这些文件都没有在切片软件、CAD 或绘图软件中打开过。可以读取由平面、圆柱面、圆锥面和球面构成的实体的 STEP 文件（草图轮廓拉伸成的棱柱也以此格式写出），读取内容的质量和惯性由其三角形计算，机箱的 DXF 图纸可以带有按标准比例的纸张图框；这些 STEP 文件都没有在 CAD 软件中打开过。命令行可以检查网格能否打印（壳体、亏格、开放边、翻转的曲面、回转半径）、焊接并翻转到正确方向、换算数值和角度（英寸分数、度分秒）、列出螺栓圆孔、按含税方式分摊物料清单成本、测量点、将设置与默认值比较、汇总草图并从模板创建新项目；这些都没有在机器上试过。可以读写其他程序的文件（压缩的 3MF 包、宽容的 STL、PLY、OFF、DXF 面、面片化 STEP 和 SVG 图纸），可以转换、缩放、旋转、镜像、阵列重复实体，用平面或盒子切割并求截面，还可以根据与厂商公开表格核对过（未与标准原文核对）的表格计算 ISO 286 的极限与配合；这些都没有用其他程序的文件或在机器上试过。设计的历史是一张依赖关系图（带公式和单位的参数、对与坐标轴对齐的长方体的操作及精确的布尔运算、只处理编辑所涉及部分的重建、每个节点带代码的错误，以及命令 `history-check`）；草图求解器的数值引擎是独立的 crate；窗口使用套件的停靠框架布局（可移除、放回、移动、浮动和折叠的面板，工作区和菜单栏）。这些只在其自身测试生成的历史上试过，窗口从未在屏幕上打开过。2D 图纸页（历史中实体的视图含可见和隐藏棱线、通过 id 绑定到历史节点和草图并随编辑更新且能指出孤立项的尺寸、图层、绑定到由历史导出的物料清单且序号不变的气球、带剖面线的剖视图与局部放大图、ISO 286 公差、链式与坐标尺寸、修订表、标题栏、断裂视图、带引线的注释、零件的自由属性、SVG、PDF 和 DXF 文件、命令 `drawing-check` 与 `drawing-export` 以及窗口面板）只在其自身测试生成的实体和草图上试过，没有任何文件在绘图软件中打开过。 项目还可以放在套件的单个 `.eh3d` 文件的 `cad` 分支中（每个程序维护自己的分支）：本程序按 `pcb` 分支描述的电路板生成外壳，在电路板改变时提示，让支柱随孔移动，检查元件占位是否有空间，开出连接器开口，并交回 STL、展开的各个面和支柱位置；另有基于稳定名称的选择器，以及参数与限值对照表。电路板程序会写出该描述，但此处尚未读取过它写出的文件，因此仅用测试虚构的电路板试过。窗口的“文件”菜单可以打开、保存此类文件并列出其分支，保留导入的原件，并为外壳导入电路板；`sketch-check` 命令报告草图文件中错误或“差一点”的地方。这些都未在屏幕上看过，也未在真实设计上试过。项目可以保存变体（变量的命名取值），可应用、检查并各自导出为一个文件；草图中的尺寸可以设为参考尺寸（只读取，不约束）；窗口可以编辑 `.eh3d` 项目的标题和说明，并用受信任的公钥校验各分支的签名。这些仅经过测试验证，新窗口尚未在屏幕上查看过。变体还可以停用和启用步骤，变量可以跟随草图的参考尺寸，变体可以连同其数据以表格形式写出并读回；这些同样仅经过测试验证。STEP 文件包含整个模型：拉伸体、凹槽和散热片作为外壳的一部分，放置的零件以及旋转体和扫掠体以其精确曲面写出（无法这样写出的，例如与轴相触的旋转圆，则作为由平面构成的实体；由部分回转扫掠出的球面可以读回，二进制 STL 和 DXF 文件的颜色也会显示）；尚未有任何 CAD 软件打开过它。还可以与其他程序交换文件：含椭圆、样条和图块的 DXF 图纸可读为草图，实体可从二进制 glTF 读取并写出，IDF 3.0 电路板文件可读为电路板并写回，`mesh-draft-check` 检查实体能否从两半模具中脱出。这些都仅经过测试验证，所用文件由本程序生成或手工编写。草图窗口有椭圆、样条曲线和切线工具，拉伸或挖槽可以只取草图中的部分轮廓；两者都尚未在屏幕上查看过。

---

> **安全（safety）与信息安全现状：** 本仓库刚刚起步，不是安全系统（safety）。这里写的任何内容都不能取代机器及其控制器的限位、联锁和急停。

## 📋 速览

| | |
|---|---|
| 版本 | `0.2.7` |
| 成熟度 | 脚手架 |
| 测试 | 2411 |
| 技术栈 | Rust, Markdown, Python 3.10+ |
| 真实硬件 | 尚未在硬件上运行 |

**跳转到：** [概述](#-概述) · [架构](#-架构) · [快速开始](#-快速开始) · [测试](#-测试) · [仓库结构](#-仓库结构) · [相关项目](#-相关项目)

## 🚦 项目状态

每一行是本仓库的一个部分，灯号表示它今天做到了哪一步。内容依据仓库能够展示的证据（测试、构建、运行），而不是计划。

🟢 已完成并验证 · 🟡 可用，有已知限制 · 🟠 部分完成或尚未验证 · 🔴 未完成或不可用

| 领域 | 状态 | 在这里的含义 |
|---|---|---|
| 仓库检查 | 🟡 | 仓库检查、图片检查以及基础部分的 4 个测试都在 CI 中运行并通过。 |
| 测试 | 🟡 | Rust 库的 2411 个测试和基础部分的 4 个测试在计算机上通过。它们只使用测试自己生成的模型。 |
| 真实硬件 | 🟠 | 没有在任何机器或电路板上运行过：这里没有任何内容在硬件上试过。 |
| 计划的功能 | 🟠 | 部分完成：已有带孔、立柱和螺钉固定盖子的参数化外壳、OpenSCAD 风格的脚本、装配检查、项目文件中的外壳配方，以及只有本程序读过其文件的首个 STEP 写出器；已有带约束、求解器和绘制窗口的 2D 草图，它保存在项目文件中，可从一个面拉伸或切入该面，但其窗口尚未在屏幕上打开过；已有孔和立柱的阵列，以及附带放热量估算的散热片，只在测试生成的模型上试过；已有目录零件（来自库文件的型材、螺钉和角码）放入模型并给出物料清单和各材料质量的功能，只在虚构的零件上试过；已有这些零件的简易装配（把一个零件沿一个轴相对另一个零件放置，并检查哪些零件共享体积），只在虚构的零件上试过。已有 2D 图纸页（视图、随模型更新的尺寸、图层和绑定物料清单的气球），只在测试生成的实体上试过。 |
| 需求 | 🟠 | 45 项需求均处于原型阶段（FCAD-001 至 FCAD-045，见 docs/REQUIREMENTS.md），尚无任何一项经过验证。 |

## 🎯 概述

* **计划中：** EH3D-PHOENIX-CAD 计划成为专注于外壳、机箱和散热器设计的参数化机械 CAD，形态是带窗口的库、命令行界面，并在适用时提供一种服务器任务。库已带着第一个参数化外壳、显示模型树、属性、3D 视图和俯视图（可用鼠标拖动孔和立柱，并测量距离和角度）的窗口（从未在屏幕上打开过）以及 `check` 命令存在；服务器任务尚不存在，散热片（附带放热量估算）不在 STEP 文件中，STEP 文件只由本程序读回过。
* **项目附件：** 窗口带有套件的“附件”面板（“视图”，或 *文件 > 套件项目*）：列出 `.eh3d` 项目中的数据手册、说明书和其他文件，可添加（文件或仅链接）、关联到元件、确认后提取和删除，并在列表旁显示；程序、脚本和未知类型在离开项目前会先询问，不会下载任何内容，安装包附带 PDF 库（PDFium）及其许可证。仅经过测试验证，从未在屏幕上试用。
* **在内部查看其他程序的文件：** 项目的 3D 或平面 DXF 附件、导入时保留的原始文件或磁盘上的任意文件（*文件 > 查看 3D 或 DXF 文件*，`--viewer FILE`）显示为带明暗的实体或线条，并给出尺寸、闭合时的体积、能否放入盒内、正交视图以及两顶点间的距离。不写入任何内容；限制见 `[model_view]` 节。表面可在锐边之间平滑显示；剖切查看内部时，可用带剖面线的面封闭切口，并给出其面积。剖切面可以相对坐标轴倾斜，截面可以测量（宽度、高度、轮廓长度、面积以及截面上的距离）。
* **为套件项目签名：** *套件项目 > 为套件项目签名* 以及命令 `eh3d-keygen`、`eh3d-sign` 使用仅读取的 Ed25519 私钥文件为 `cad` 分支或整个项目签名；窗口在写入任何会移除签名的内容之前会先询问（Enter 和 Esc 不写入任何内容）；命令行不询问，只提示签名已移除。私钥文件可以用密码保护（窗口新建的密钥都带密码，并可为旧密钥加上密码；新密码至少 12 个字符，已使用更短密码的密钥仍可打开），只记住密钥的路径，另一把密钥的签名只有在同意后才会被替换。
* **加密分支：** 命令 `eh3d-encrypt` 和 `eh3d-decrypt`（窗口中也有，带密码框）用至少 12 个字符的密码保护套件项目的分支 `cad` 或 `docs/cad`，并可重新以明文写出。窗口打开带有加密分支的文件时会询问其密码，密码仅在项目打开期间保存在内存中（绝不写入文件、日志或设置），关闭时清除；保存时分支会再次加密写入；其他命令可用 `--password-stdin` 读取并保存加密分支（服务器命令除外）；其文件的名称和大小仍然可见，忘记的密码无法找回。该加密未经独立审查。
* **带操作历史的项目：** 窗口可编辑此类项目的外壳并保存，历史保持不变；更新版本或已损坏的历史会使项目以只读方式打开并说明原因。
* **不会覆盖另一个程序保存过的项目：** 窗口记录它打开或保存时的内容标记；如果期间另一个程序写入了 `.eh3d` 文件，窗口不写入任何内容，并提供重新读取或另存为其他名称。
* **未保存工作的恢复副本:** 每 5 分钟 (`autosave.minutes`,0 表示关闭),窗口在图纸旁写入一份副本,绝不覆盖图纸本身;下次若副本更新,则询问是否恢复;保存或放弃后副本即删除。加密的 `.eh3d` 文件的副本同样加密。尚未命名的图纸复制到用户的设置文件夹。仅经过测试,从未在屏幕上试用。

## 🧩 在 EH3D 中的角色

EH3D-PHOENIX-CAD 是 EH3D Fabrication Suite 的 PHOENIX 系列的一部分。它将做什么、暂时不做什么、需求以及与其他仓库的关系都写在 `docs/` 文件夹中。

<p align="center">
  <img src="images/screens/zh/phoenix-cad-01-box.png" alt="EH3D-PHOENIX-CAD window" width="49%">
  <img src="images/screens/zh/phoenix-cad-02-sketch.png" alt="EH3D-PHOENIX-CAD sketch" width="49%">
  <img src="images/screens/zh/phoenix-cad-03-view.png" alt="EH3D-PHOENIX-CAD view of a 3D file cut open" width="49%">
  <img src="images/screens/zh/phoenix-cad-04-signature.png" alt="EH3D-PHOENIX-CAD signing the suite project" width="49%">
</p>

## 🏛️ 架构

<p align="center">
  <img src="images/architecture.svg" alt="EH3D-PHOENIX-CAD 的架构：谁在使用、包含什么、依赖什么" width="100%">
</p>

本仓库各部分如何协作：谁在使用它、它包含什么、它依赖什么。图片由 `docs/architecture.json` 绘制，并与代码核对。

## 🚀 快速开始

需要 Python 3.10 或更高版本；无需安装任何东西。

```bash
python -I tools/ci_validate.py
python -I tools/make_architecture.py --check
python -I tools/make_structure.py --check --readmes
python -I -m unittest discover -s tools -p "test_*.py"
```

试用该程序（需要 Rust；窗口需要 `--features gui`）：

```bash
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run -p eh3d-phoenix-cad -- eh3d-save crates/eh3d-phoenix-cad/examples/box.phoenixproj job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-info job.eh3d
cargo run -p eh3d-phoenix-cad -- eh3d-keygen --out mine.key
cargo run -p eh3d-phoenix-cad -- eh3d-sign job.eh3d --key mine.key
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --check --text
cargo run -p eh3d-phoenix-cad -- variants job.eh3d --figures
cargo run -p eh3d-phoenix-cad -- variables job.eh3d --text
cargo run -p eh3d-phoenix-cad -- select job.eh3d "edges|Z"
cargo run -p eh3d-phoenix-cad -- params job.eh3d --text
cargo run -p eh3d-phoenix-cad -- panels job.eh3d faces.svg
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/plate.phoenixproj
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- bill crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- library crates/eh3d-phoenix-cad/examples/chassis.phoenixlib
cargo run -p eh3d-phoenix-cad -- check crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- interference crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --out box-sketch.dxf
cargo run -p eh3d-phoenix-cad -- sketch-export crates/eh3d-phoenix-cad/examples/box.phoenixsketch --format dxf --tool-diameter "1 mm" --tool-side inside --out box-path.dxf
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --tools
cargo run -p eh3d-phoenix-cad -- placements crates/eh3d-phoenix-cad/examples/assembly.phoenixproj --explode 50
cargo run -p eh3d-phoenix-cad -- clearance crates/eh3d-phoenix-cad/examples/assembly.phoenixproj
cargo run -p eh3d-phoenix-cad -- cutplan crates/eh3d-phoenix-cad/examples/frame.phoenixproj --text
cargo run -p eh3d-phoenix-cad -- holes crates/eh3d-phoenix-cad/examples/box.phoenixproj --text --lang es
cargo run -p eh3d-phoenix-cad -- balance crates/eh3d-phoenix-cad/examples/frame.phoenixproj --lang de
cargo run -p eh3d-phoenix-cad -- revolve crates/eh3d-phoenix-cad/examples/plate.phoenixproj --axis y --angle 90 --material PLA
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format stl --out box.stl
cargo run -p eh3d-phoenix-cad -- export crates/eh3d-phoenix-cad/examples/box.phoenixproj --format svg --view front --out box-front.svg
cargo run --release -p eh3d-phoenix-cad --features gui -- crates/eh3d-phoenix-cad/examples/box.phoenixproj
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixproj --shot box.png
cargo run --release -p eh3d-phoenix-cad --features gui -- gui crates/eh3d-phoenix-cad/examples/box.phoenixsketch --view sketch --shot sketch.png
```

在窗口中，设置文件（`--config`，或用户文件夹中的 `settings-phoenix-cad.cfg`）的 `[key]` 段可以更改菜单项的快捷键，例如 `tools.variants = Ctrl+K` 或 `none`；占用其他菜单项按键、可能被输入到文本框，或使用 Escape、Enter、Delete、Backspace、Ctrl+A 的行会被拒绝，状态栏会说明原因。被其他程序修改过的普通项目或草图文件，需再次保存才会覆盖。**工具 > 有新版本时通知我**（开启之前一直关闭）最多每天一次向 GitHub 查询最新发布版本并校验其签名记录；不下载、不安装任何内容，也不发送任何关于您或您的文件的信息。

## 🧪 测试

Rust 库有 2411 个测试（`cargo test`），基础部分有 4 个（`python -I -m unittest discover -s tools -p "test_*.py"`）；全部在计算机上通过。CI 运行仓库检查、图片检查、基础部分的测试，对 Rust 代码还运行格式检查、把警告当作错误的 clippy，以及 Linux 和 Windows 上的测试，并用 clippy（`--features gui`）检查窗口。 上述数字也包括文档中的示例；当 README 写的数字不同时，CI 会失败。

## 🏗️ 构建与发布

版本号位于 `VERSION` 文件和 `eh3d.project.json`，每个版本在 [CHANGELOG.md](CHANGELOG.md) 中都有条目。程序用 `cargo build --release` 构建（窗口需加 `--features gui`）；版本发布在 GitHub 上。

## 📂 仓库结构

<p align="center">
  <img src="images/repository-structure.svg" alt="EH3D-PHOENIX-CAD 的仓库结构" width="100%">
</p>

<details>
<summary>目录树的文本版</summary>

```text
EH3D-PHOENIX-CAD/
├── docs/
│   ├── architecture.json structure.json         两张图的数据
│   ├── SCOPE.md REQUIREMENTS.md                 计划内容及其需求
│   ├── DEPENDENCIES.md THREAT_MODEL.md          与其他仓库的关系和威胁模型
│   ├── DECISIONS.md STATUS.md                   适用的决策和如实的状态
│   ├── NOT_YET.md RULES.md                      留待以后的想法和编写代码的规则
│   ├── ERROR_CODES.md                           诊断代码 PHOENIX-<领域>-<NNN>
│   ├── EXPRESSIONS.md                           参数公式所用的语言
│   ├── PROJECT_DOMAIN.md                        项目文件中的外壳配方
│   ├── SKETCH.md                                2D 草图：约束、求解器、项目文件和拉伸
│   ├── HISTORY.md                               作为图的历史、棱柱实体与求解器 crate
│   ├── DRAWING.md                               图纸页：视图、尺寸、气球与图层
│   ├── CATALOG.md                               零件目录：库、物料清单、切割清单
│   ├── ASSEMBLY.md                              简易装配：约束与干涉检查
│   ├── BOARD_INTERCHANGE.md                     .eh3d 文件中的电路板与外壳
│   ├── EXPORT.md                                导出：STL 实体、DXF 与 SVG 图纸
│   └── adr/                                     已接受的决策记录
├── Cargo.toml Cargo.lock                        Rust 工作区及其锁定的依赖
├── rust-toolchain.toml                          固定的 Rust 工具链
├── crates/                                      模型：外壳、零件、草图、历史、求解器、脚本、窗口
├── AGENTS.md                                    修改仓库的人需遵守的规则
├── tools/                                       仓库检查、其测试以及图片工具
├── images/                                      横幅图以及架构和仓库结构图片
├── .github/                                     CI 与仪表板工作流、Issue 和 PR 模板
├── eh3d.project.json                            清单：版本、角色、成熟度和构建命令
├── VERSION                                      仓库的版本
├── CHANGELOG.md                                 每个版本的变更
├── SECURITY.md SUPPORT.md                       如何报告漏洞及在哪里提问
└── CONTRIBUTING.md CODE_OF_CONDUCT.md LICENSE   参与贡献、行为准则和许可证
```

</details>

## 🗺️ 路线图与已知限制

**目前已知的限制**

* 早期代码：外壳的模型及其草图、拉伸和切除，仅在它自己的测试生成的模型上试过；没有在机器上运行过任何东西，也没有经过验证的需求。

**下一步**

* 让电路板工具读写项目格式的机械领域，在 CAD 程序中打开 STEP 文件，之后再把装配扩展到沿一个轴的约束之外，并把散热片的估算与测量对比，各自带测试。

## 🌍 语言

README 和文本提供英语、西班牙语、法语、意大利语、德语、汉语、日语和欧洲葡萄牙语版本。

## 🔗 相关项目

* [EH3D-DOCS](https://github.com/JuanenRac/EH3D-DOCS)：套件地图、架构、约定和共享检查
* [EH3D-COMMON](https://github.com/JuanenRac/EH3D-COMMON)：孔所使用的对象标识（UUID v7）；以后还有项目容器和诊断 crate
* [EH3D-CORE-LIBS](https://github.com/JuanenRac/EH3D-CORE-LIBS)：二维几何库，其偏移功能用于在草图图纸中补偿刀具半径
* 计划中的关系，尚未构建（EH3D-PHOENIX-PCB, EH3D-THERMAL-LAB）：见 [docs/DEPENDENCIES.md](docs/DEPENDENCIES.md)

## 📚 文档

* [套件的约定](https://github.com/JuanenRac/EH3D-DOCS/blob/main/docs/CONVENTIONS.md)
* [变更日志](CHANGELOG.md)
* [范围、需求、依赖、威胁模型和决策](docs/SCOPE.md)
* [与 EH3D 服务器的连接：保存在服务器上的项目和报告](docs/SERVER.md)
* [套件项目（`.eh3d`）中的电路板与外壳](docs/BOARD_INTERCHANGE.md)

## 🤝 参与贡献与社区

* 提交 pull request 之前运行 `python -I tools/ci_validate.py` 和基础部分的测试：必须全部通过。见 [CONTRIBUTING.md](CONTRIBUTING.md) 和[行为准则](CODE_OF_CONDUCT.md)。
* README 有八种语言：修改文字时要同步修改全部八个文件，两张图片由 `tools/make_architecture.py` 和 `tools/make_structure.py` 根据 `docs/architecture.json` 和 `docs/structure.json` 绘制。
* 请私下报告漏洞：[SECURITY.md](SECURITY.md)。问题、想法和报告：electrohobby3d@gmail.com（[SUPPORT.md](SUPPORT.md)）。

## 👤 作者

**JuanenRac (Electro Hobby 3D)** · electrohobby3d@gmail.com

## 📜 许可证

软件：GPL-3.0-or-later。见 [LICENSE](LICENSE)。套件的硬件设计使用 CERN OHL-S。
