import { test, expect } from '@playwright/test';
import { AppShellRobot } from '../robots/app-shell.robot';

test('la ventana nativa arranca y muestra el shell de Angular', async () => {
  const app = await AppShellRobot.connect();
  await expect(app.heading()).toHaveText('Biblioteca');
});
