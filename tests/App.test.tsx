// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
import { expect, open, test } from "nsh/test";

const openDesktopApp = () => open(".", { platform: "macos" });

test("shows the motor control shell", async () => {
  const app = await openDesktopApp();
  expect(app.texts()).toContain("YnMotorCtrl");
  expect(app.texts()).toContain("设备");
  expect(app.texts()).toContain("链路离线");
});

test("connects a device and starts sampling", async () => {
  const app = await openDesktopApp();
  await app.press("text:扫描设备");
  await app.press("id:connect-/dev/cu.debug-console");
  expect(app.texts()).toContain("串口已打开：/dev/cu.debug-console，等待下位机响应");
  expect(app.texts()).toContain("断开");
  await app.press("text:监控");
  await app.press("text:开始采样");
  expect(app.texts()).toContain("采样中：pipe0 / pipe3 / pipe4 / pipe5");
});

test("motor controls require a connected device", async () => {
  const app = await openDesktopApp();
  await app.press("text:控制");
  await app.press("text:启动电机");
  expect(app.texts()).toContain("请先连接设备");
  await app.press("text:设备");
  await app.press("text:扫描设备");
  await app.press("id:connect-/dev/cu.wlan-debug");
  await app.press("text:控制");
  await app.press("text:启动电机");
  expect(app.texts()).toContain("启动命令已发送，等待下位机确认（目标 1200 rpm）");
  expect(app.texts()).toContain("确认中");
});

test("pauses and clears logs", async () => {
  const app = await openDesktopApp();
  await app.press("text:日志");
  await app.press("text:暂停");
  expect(app.texts()).toContain("已暂停");
  await app.press("text:继续");
  await app.press("text:清空");
  expect(app.texts()).toContain("日志已清空");
});

test("changes the baud rate from the settings dropdown", async () => {
  const app = await openDesktopApp();
  await app.press("text:设置");
  await app.press("role:combobox[波特率]");
  await app.press("role:option[9600 bps]");
  expect(app.texts()).toContain("9600 bps");
});
