// The playground, used as a visitor uses it: in a browser, by typing and
// pressing.
//
// `scripts/check_playground_page.mjs` checks what the page knows without a
// browser. This checks what only a browser shows: that the page loads the
// checker, that typing is answered, that every button does what it says,
// that the coloured text stays under the text typed, and that the page
// fits a phone.
import { test, expect } from "@playwright/test";

const WRONG = "agent main() -> String:\n    return 42\n";

/** Open the page and wait for the checker; collect anything the page reports as broken. */
async function open(page, address = "/") {
  const broken = [];
  page.on("pageerror", (problem) => broken.push(`pageerror: ${problem.message}`));
  page.on("console", (message) => {
    if (message.type() === "error") broken.push(`console.error: ${message.text()}`);
  });
  await page.goto(address);
  await expect(page.locator("body")).toHaveAttribute("data-ready", "true");
  return broken;
}

const summary = (page) => page.locator("#summary");
const standing = (page) => page.locator("#standing");
const source = (page) => page.locator("#source");
const suggested = (page) => page.locator("#edits button:not(.back)");

test("opens on a small application that has no errors", async ({ page }) => {
  const broken = await open(page);
  await expect(page.locator("#title")).not.toHaveText("");
  await expect(page.locator("#file")).toHaveText("a-small-application.cor");
  await expect(summary(page)).toHaveText(/^No errors/);
  await expect(summary(page)).toHaveAttribute("data-ok", "true");
  await expect(standing(page)).toContainText("as written");
  await expect(page.locator("#example button[aria-current=true]")).toHaveCount(1);
  expect(await page.locator("#example button").count()).toBeGreaterThan(40);
  expect(broken).toEqual([]);
});

test("typing a wrong program is answered with the line that is wrong", async ({ page }) => {
  const broken = await open(page);
  await source(page).fill(WRONG);
  await expect(summary(page)).toHaveText("1 error");
  await expect(summary(page)).toHaveAttribute("data-ok", "false");
  await expect(standing(page)).toContainText("it is not run here");
  await expect(page.locator("#problems li")).toHaveCount(1);
  await expect(page.locator("#gutter b")).toHaveText("2");
  await expect(page.locator("#paint .wrong")).toHaveCount(1);
  await expect(page.locator("#paint .wrong")).toContainText("return 42");

  // Pressing the problem's place puts the caret on its line.
  await page.locator("#problems li button").click();
  await expect(source(page)).toBeFocused();
  const caret = await source(page).evaluate((box) => box.selectionStart);
  const line = WRONG.slice(0, caret).split("\n").length;
  expect(line).toBe(2);

  // Typing the fix, key by key, is answered too.
  await source(page).fill("");
  await source(page).pressSequentially('agent main() -> String:\n    return "ok"\n', { delay: 2 });
  await expect(summary(page)).toHaveText(/^No errors/);
  await expect(page.locator("#problems li")).toHaveCount(0);
  expect(broken).toEqual([]);
});

test("the coloured text is the text typed, line for line", async ({ page }) => {
  await open(page);
  for (const text of [WRONG, 'agent main() -> String:\n    """\n    two lines # not a comment\n    """\n    return "x"\n', ""]) {
    await source(page).fill(text);
    await expect(page.locator("#paint")).toHaveText(text, { useInnerText: false });
    const shown = await page.evaluate(() => ({
      painted: document.getElementById("paint").textContent,
      typed: document.getElementById("source").value,
      numbers: document.getElementById("gutter").textContent.split("\n").length,
    }));
    expect(shown.painted).toBe(shown.typed);
    expect(shown.numbers).toBe(text.split("\n").length);
  }
  await source(page).fill(WRONG);
  await expect(page.locator("#paint .keyword").first()).toHaveText("agent");
  await expect(page.locator("#paint .type").first()).toHaveText("String");
  await expect(page.locator("#paint .number").first()).toHaveText("42");

  // The text typed and its colours are drawn in the same place and size.
  const boxes = await page.evaluate(() => {
    const at = (id) => {
      const box = document.getElementById(id).getBoundingClientRect();
      const style = getComputedStyle(document.getElementById(id));
      return { left: Math.round(box.left), top: Math.round(box.top), font: `${style.fontSize} ${style.lineHeight} ${style.fontFamily}` };
    };
    return { painted: at("paint"), typed: at("source") };
  });
  expect(boxes.painted).toEqual(boxes.typed);
});

test("a suggested edit is refused, and can be put back", async ({ page }) => {
  const broken = await open(page);
  const offered = await suggested(page).count();
  expect(offered).toBeGreaterThanOrEqual(3);
  const written = await source(page).inputValue();
  for (let index = 0; index < offered; index += 1) {
    await suggested(page).nth(index).click();
    await expect(suggested(page).nth(index)).toHaveAttribute("aria-pressed", "true");
    await expect(summary(page)).toHaveAttribute("data-ok", "false");
    await expect(standing(page)).toContainText("it is not run here");
    expect(await source(page).inputValue()).not.toBe(written);
    expect(await page.locator("#problems li").count()).toBeGreaterThan(0);
  }
  await page.locator("#edits button.back").click();
  await expect(summary(page)).toHaveText(/^No errors/);
  await expect(standing(page)).toContainText("as written");
  expect(await source(page).inputValue()).toBe(written);
  // No edit is pressed, and "As written" is.
  await expect(page.locator("#edits button:not(.back)[aria-pressed=true]")).toHaveCount(0);
  await expect(page.locator("#edits button.back")).toHaveAttribute("aria-pressed", "true");
  expect(broken).toEqual([]);
});

test("the recorded run is beside the example as written, and never beside an edit", async ({ page }) => {
  await open(page);
  const run = page.locator("#run");
  await expect(run).toBeVisible();
  await expect(page.locator("#recorded")).toContainText("Recorded");
  expect(await page.locator("#steps li").count()).toBeGreaterThanOrEqual(3);
  await expect(page.locator("#steps li").first()).toContainText("GET /cards");

  await suggested(page).first().click();
  await expect(run).toBeHidden();
  await page.locator("#edits button.back").click();
  await expect(run).toBeVisible();

  await source(page).pressSequentially(" ");
  await expect(run).toBeHidden();

  await open(page, "/?example=calc");
  await expect(page.locator("#run")).toBeHidden();
});

test("the search box narrows the list, and pressing an example opens it", async ({ page }) => {
  await open(page);
  // The whole list is one press away from the examples the page opens on.
  await expect(page.locator("#all")).toBeHidden();
  await page.locator("#start button.all").click();
  await expect(page.locator("#all")).toBeVisible();
  const all = await page.locator("#example button").count();
  await page.locator("#find").fill("table");
  const found = page.locator("#example button");
  await expect(found).not.toHaveCount(all);
  expect(await found.count()).toBeGreaterThan(0);

  const before = await page.locator("#file").textContent();
  const picked = found.filter({ hasNot: page.locator("[aria-current=true]") }).last();
  const name = await picked.textContent();
  await picked.click();
  await expect(page.locator("#title")).toHaveText(name);
  await expect(page.locator("#file")).not.toHaveText(before);
  await expect(summary(page)).toHaveText(/^No errors/);

  await page.locator("#find").fill("no example is called this");
  await expect(page.locator("#example button")).toHaveCount(0);
  await expect(page.locator("#example")).toContainText("No example matches");
});

test("the Tab key types four spaces and stays in the editor", async ({ page }) => {
  await open(page);
  await source(page).fill("");
  await source(page).focus();
  await page.keyboard.press("Tab");
  await page.keyboard.type("x");
  await expect(source(page)).toBeFocused();
  expect(await source(page).inputValue()).toBe("    x");
});

test("a link opens an example, and one of its edits", async ({ page }) => {
  await open(page, "/?example=tables");
  await expect(page.locator("#file")).toHaveText("tables.cor");
  await expect(summary(page)).toHaveText(/^No errors/);

  await open(page, "/?example=a-small-application&edit=2");
  await expect(page.locator("#file")).toHaveText("a-small-application.cor");
  await expect(suggested(page).nth(1)).toHaveAttribute("aria-pressed", "true");
  await expect(summary(page)).toHaveAttribute("data-ok", "false");

  await open(page, "/?example=no-such-example");
  await expect(page.locator("#file")).toHaveText("a-small-application.cor");
});

test.describe("on a phone", () => {
  test.use({ viewport: { width: 390, height: 844 }, hasTouch: true });

  test("the page fits the screen and still answers", async ({ page }) => {
    const broken = await open(page);
    const fits = () => page.evaluate(() => document.documentElement.scrollWidth <= window.innerWidth);
    expect(await fits()).toBe(true);
    await suggested(page).first().click();
    await expect(summary(page)).toHaveAttribute("data-ok", "false");
    expect(await fits()).toBe(true);
    await source(page).fill(WRONG);
    await expect(summary(page)).toHaveText("1 error");
    expect(await fits()).toBe(true);
    expect(broken).toEqual([]);
  });
});

test.describe("in the dark", () => {
  test.use({ colorScheme: "dark" });

  test("the page is dark and its text can be read", async ({ page }) => {
    await open(page);
    const seen = await page.evaluate(() => {
      const light = (colour) => {
        const [red, green, blue] = colour.match(/[0-9.]+/g).map(Number);
        return (0.2126 * red + 0.7152 * green + 0.0722 * blue) / 255;
      };
      return {
        page: light(getComputedStyle(document.body).backgroundColor),
        text: light(getComputedStyle(document.body).color),
        typed: light(getComputedStyle(document.getElementById("paint")).color),
      };
    });
    expect(seen.page).toBeLessThan(0.2);
    expect(seen.text).toBeGreaterThan(0.7);
    expect(seen.typed).toBeGreaterThan(0.7);
  });
});

test("the page opens on a few examples, each one press away, with a short note", async ({ page }) => {
  const broken = await open(page);
  const tabs = page.locator("#start button:not(.all)");
  expect(await tabs.count()).toBe(6);
  await expect(page.locator("#start button[aria-current=true]")).toHaveText("A whole application");
  // A note a newcomer can read: two sentences, not the catalog's paragraph.
  const words = (await page.locator("#pitch").innerText()).split(/\s+/).length;
  expect(words).toBeLessThan(45);

  await tabs.filter({ hasText: "A table" }).click();
  await expect(page.locator("#file")).toHaveText("tables.cor");
  await expect(page.locator("#start button[aria-current=true]")).toHaveText("A table");
  await expect(summary(page)).toHaveText(/^No errors/);
  await expect(page.locator("#start button.all")).toContainText("examples");
  expect(broken).toEqual([]);
});

test("an example outside the opening ones shows its first sentence, and the rest on request", async ({ page }) => {
  await open(page, "/?example=parallel-cancellation");
  const pitch = page.locator("#pitch");
  const short = await pitch.innerText();
  await pitch.getByRole("button", { name: "More" }).click();
  const whole = await pitch.innerText();
  expect(whole.length).toBeGreaterThan(short.length);
  await expect(pitch.getByRole("button", { name: "More" })).toHaveCount(0);
});

test("what Corvid says is beside the program on a wide screen", async ({ page }) => {
  await open(page);
  const boxes = await page.evaluate(() => {
    const box = (selector) => document.querySelector(selector).getBoundingClientRect();
    return { program: box(".panes"), answer: box(".answer") };
  });
  expect(boxes.answer.left).toBeGreaterThanOrEqual(boxes.program.right - 1);
  expect(Math.abs(boxes.answer.top - boxes.program.top)).toBeLessThan(2);
});
