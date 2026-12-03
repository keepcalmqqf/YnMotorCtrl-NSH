import { open, test } from "nsh/test";

// Screenshots need a real platform that draws the app:
//   nsh test Screenshots.test.tsx --target macos --display 1
// Headless runs pass without writing files.
test("capture the desktop UI", async () => {
  const app = await open(".", { platform: "macos" });
  await app.setViewport(1240, 820);

  const first = await app
    .screenshot("screenshots/device-light.png")
    .catch((error) => {
      if (String(error).includes("needs a real platform")) return null;
      throw error;
    });
  if (first === null) return;

  await app.press("text:扫描设备");
  await app.press("id:connect-/dev/cu.debug-console");
  await app.screenshot("screenshots/device-connected-light.png");

  await app.press("text:控制");
  await app.screenshot("screenshots/control-light.png");
  await app.press("text:启动电机");
  await app.screenshot("screenshots/control-timeout-light.png");

  await app.press("text:监控");
  await app.press("text:开始采样");
  await app.screenshot("screenshots/monitor-light.png");

  await app.press("text:日志");
  await app.screenshot("screenshots/log-light.png");

  await app.press("text:设置");
  await app.screenshot("screenshots/settings-light.png");

  await app.setColorScheme("dark");
  await app.press("text:设备");
  await app.screenshot("screenshots/device-dark.png");
  await app.press("text:控制");
  await app.screenshot("screenshots/control-dark.png");
  await app.press("text:监控");
  await app.screenshot("screenshots/monitor-dark.png");
  await app.press("text:日志");
  await app.screenshot("screenshots/log-dark.png");
  await app.press("text:设置");
  await app.screenshot("screenshots/settings-dark.png");
});
