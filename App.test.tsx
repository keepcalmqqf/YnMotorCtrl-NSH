// The Rust root tested from TypeScript: `nsh test` runs this file in a
// headless runner it builds with the crate, and `open(".")` starts the root
// (`nsh.json` "root").
import { expect, open, test } from "nsh/test";

test("shows the motor control shell", async () => {
  const app = await open(".");
  expect(app.texts()).toContain("YnMotorCtrl");
  expect(app.texts()).toContain("设备");
  expect(app.texts()).toContain("链路离线");
});

test("connects a device and starts sampling", async () => {
  const app = await open(".");
  await app.press("text:扫描设备");
  await app.press("text:连接");
  expect(app.texts()).toContain("链路在线");
  expect(app.texts()).toContain("已连接");
  await app.press("text:监控");
  await app.press("text:开始采样");
  expect(app.texts()).toContain("采样中");
});

test("motor controls require a connected device", async () => {
  const app = await open(".");
  await app.press("text:控制");
  await app.press("text:启动电机");
  expect(app.texts()).toContain("请先连接设备");
  await app.press("text:设备");
  await app.press("text:扫描设备");
  await app.press("text:连接");
  await app.press("text:控制");
  await app.press("text:启动电机");
  expect(app.texts()).toContain("启动命令已发送");
  expect(app.texts()).toContain("运行中");
});

test("pauses and clears logs", async () => {
  const app = await open(".");
  await app.press("text:日志");
  await app.press("text:暂停");
  expect(app.texts()).toContain("已暂停");
  await app.press("text:继续");
  await app.press("text:清空");
  expect(app.texts()).toContain("日志已清空");
});
