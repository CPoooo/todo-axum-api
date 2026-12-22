// Uses the built page in a real browser, the way a visitor would. It runs the
// Chrome that's installed, or the one that CHROME points to.
import assert from "node:assert/strict";
import { after, before, beforeEach, test } from "node:test";
import { chromium } from "playwright-core";
import { serve } from "./serve.mjs";

let server, browser, page, requests;

before(async () => {
  server = await serve(0);
  const { CHROME } = process.env;
  browser = await chromium.launch(
    CHROME ? { executablePath: CHROME, args: ["--no-sandbox"] } : { channel: "chrome" },
  );
});

after(async () => {
  await browser?.close();
  server?.close();
});

beforeEach(async (t) => {
  const context = await browser.newContext();
  t.after(() => context.close());
  page = await context.newPage();
  page.on("pageerror", (error) => assert.fail(error));
  requests = [];
  page.on("request", (request) => requests.push(request.url()));
  await page.goto(`http://127.0.0.1:${server.address().port}/`);
  await page.locator("body.ready").waitFor();
});

const add = async (title) => {
  await page.getByLabel("New todo").fill(title);
  await page.getByRole("button", { name: "Add" }).click();
};
const status = () => page.locator("#status strong").textContent();
const answer = async () => JSON.parse(await page.locator("#answer").textContent());

test("adds, finishes and deletes a todo, and shows each request", async () => {
  await add("Buy milk");
  await page.locator("#status", { hasText: "201 Created" }).waitFor();
  assert.equal((await answer()).todo.title, "Buy milk");
  assert.equal(await page.getByLabel("Path").inputValue(), "/todos");

  await page.getByRole("checkbox", { name: "Buy milk" }).check();
  await page.locator("#answer", { hasText: '"completed": true' }).waitFor();
  assert.equal(await page.getByLabel("Method").inputValue(), "PATCH");

  await page.getByRole("button", { name: "Delete Buy milk" }).click();
  await page.locator("#status", { hasText: "204 No Content" }).waitFor();
  assert.equal(await page.locator("#list li").count(), 0);
});

test("keeps todos after a reload, and forgets them when asked", async () => {
  await add("Still here");
  await page.getByRole("checkbox", { name: "Still here" }).waitFor();
  await page.reload();
  await page.getByRole("checkbox", { name: "Still here" }).waitFor();

  page.once("dialog", (dialog) => dialog.accept());
  await page.getByRole("button", { name: "Delete everything" }).click();
  await page.getByText("Nothing here yet").waitFor();
});

test("starts empty when what it saved can't be read", async () => {
  await page.evaluate(() => localStorage.setItem("todo-axum-api", "not a snapshot"));
  await page.reload();
  await page.getByText("Nothing here yet").waitFor();
  await add("Fresh start");
  await page.getByRole("checkbox", { name: "Fresh start" }).waitFor();
});

test("every bad request gets an error with a code and a message", async () => {
  const buttons = page.locator("#mistakes button");
  const seen = new Set();
  for (let i = 0; i < (await buttons.count()); i++) {
    await buttons.nth(i).click();
    await page.waitForFunction(
      (before) => document.querySelector("#answer").textContent !== before,
      [...seen].at(-1) ?? "",
    );
    const { error } = await answer();
    assert.match(await status(), /^4\d\d /);
    assert.ok(error.code && error.message);
    seen.add(await page.locator("#answer").textContent());
  }
  assert.equal(seen.size, await buttons.count(), "every mistake has its own answer");
});

test("answers a request that was typed by hand", async () => {
  await add("Buy milk");
  await page.getByLabel("Method").selectOption("GET");
  await page.getByLabel("Path").fill("/todos?completed=false");
  await page.getByRole("button", { name: "Send" }).click();
  await page.locator("#status", { hasText: "200 OK" }).waitFor();
  assert.equal((await answer()).todos.length, 1);

  await page.getByLabel("Path").fill("//");
  await page.getByRole("button", { name: "Send" }).click();
  await page.getByText("isn’t a web address").waitFor();
});

test("shows a title as text, never as markup", async () => {
  await add("<img src=x onerror=alert(1)>");
  await page.getByRole("checkbox", { name: "<img" }).waitFor();
  assert.equal(await page.locator("#list img").count(), 0);
});

test("asks for nothing beyond its own five files", async () => {
  await add("Buy milk");
  await page.getByRole("checkbox", { name: "Buy milk" }).waitFor();
  const paths = requests.filter((url) => !url.startsWith("data:")).map((url) => new URL(url).pathname);
  assert.deepEqual([...new Set(paths)].sort(), ["/", "/api.js", "/api_bg.wasm", "/app.js", "/style.css"]);
});
