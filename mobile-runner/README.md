# 移动端自动化验证（mobile-runner）

CampusGuard 使用开源项目 [nassim-arifette/mobile-runner](https://github.com/nassim-arifette/mobile-runner) 在电脑上启动 Android 模拟器与 iOS Simulator，安装并启动真实构建产物，等待首屏可访问性文本出现并保存截图。这样日常回归不再需要每次连接真机；真机仍只用于相机扫码、Keychain、后台调度和真实校园网认证等模拟器覆盖不到的项目。

## 场景

| 文件 | 用途 |
| --- | --- |
| `android-smoke.json` | 启动 Android 模拟器、安装 APK、启动 `com.campusguard.mobile`，等待首屏 `CampusGuard` 与 `立即重连` 文本并截图 |
| `ios-smoke.json` | iOS Simulator 模板，`__IOS_UDID__` 与 `__IOS_APP__` 由运行脚本替换后安装 `.app`、启动并断言首屏文本后截图 |

## 自动执行（GitHub Actions）

`.github/workflows/mobile-verify.yml` 会在移动端或核心代码变更时运行，也可在 Actions 页面手动触发 `Mobile verification (mobile-runner)`：

- **Android**：`ubuntu-latest` 上构建三架构 Rust 库与 Release APK，启用 KVM 创建一次性 `MobileRunner` AVD；用 mobile-runner v0.2.0 自带的 `android-ui` 构建仪器化 UI Reader APK（`MOBILE_ANDROID_UI_APK`），避免页面有动画/倒计时时 `uiautomator dump` 卡住；随后安装 APK、首次启动点掉通知权限弹窗、断言首屏 `CampusGuard` 与 `立即重连` 文本并上传截图与 JSONL 结果。
- **iOS**：`macos-15-intel` 上运行 `mobile/ios/build_simulator.sh` 构建通用模拟器 `.app`，安装 Appium + XCUITest 驱动并预编译 WebDriverAgent，选择一台可用 iPhone Simulator 后执行渲染后的 `ios-smoke.json`，断言首屏并上传截图与 JSONL 结果。

## 本地运行

```bash
# 1. 安装 JDK 17 并准备 Android SDK / AVD（一次性）
mobile-runner setup android
# 2. 构建 APK 并放到场景约定位置
bash mobile/android/build_rust.sh "$ANDROID_NDK_HOME"
(cd mobile/android && ./gradlew assembleRelease --no-daemon)
mkdir -p artifacts && cp mobile/android/app/build/outputs/apk/release/app-release.apk artifacts/campusguard-android.apk
# 3. 运行场景
mobile-runner run mobile-runner/android-smoke.json artifacts/mobile-runner-android
```

iOS（需要 macOS + Xcode + Xcode Simulator runtime + Node.js + Appium）：

```bash
bash mobile/ios/build_simulator.sh
UDID="$(xcrun simctl list devices available -j | python3 -c 'import json,sys; d=json.load(sys.stdin); print(next(x["udid"] for r,ds in d["devices"].items() if "iOS" in r for x in ds if x.get("isAvailable") and x.get("name","").startswith("iPhone")))')"
APP="$PWD/mobile/ios/build/sim/Build/Products/Debug-iphonesimulator/CampusGuard.app"
sed "s/__IOS_UDID__/$UDID/; s#__IOS_APP__#$APP#" mobile-runner/ios-smoke.json > /tmp/campusguard-ios-smoke.json
mobile-runner run /tmp/campusguard-ios-smoke.json artifacts/mobile-runner-ios
```

## 覆盖边界

- 已覆盖：构建产物可安装、可启动、原生 UI 首屏渲染、首屏关键按钮存在、截图为真实运行画面。
- 尚需真机/真实网络：扫码需要相机权限和镜头；iOS Keychain、BackgroundTasks、TestFlight 安装、自签续签；校园网门户登录与同账号双设备互踢需要真实校园网账号及两台在线设备。
