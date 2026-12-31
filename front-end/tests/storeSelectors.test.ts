import test from "node:test";
import assert from "node:assert/strict";
import { readdirSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import ts from "typescript";

// zustand 5 hands a store's selector straight to React. A selector that returns a new list or
// object each time (`s.list ?? []`, `s.items.filter(…)`, `({ a: s.a })`) makes React draw the
// component again forever, so such a selector goes through `useShallow` or returns something
// that keeps its identity (a number, a string, a list held in the store).

// `npm run test:cleanup` runs in front-end/.
const src = join(process.cwd(), "src");

function files(dir: string, out: string[] = []): string[] {
  for (const name of readdirSync(dir)) {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) files(path, out);
    else if (/\.tsx?$/.test(name)) out.push(path);
  }
  return out;
}

const NEW_EACH_TIME = new Set(["filter", "map", "slice", "concat", "flatMap", "toSorted", "toReversed", "keys", "values", "entries", "from"]);

/** Whether this returned expression is a new list or object on every call. */
function fresh(node: ts.Expression): boolean {
  while (ts.isParenthesizedExpression(node) || ts.isAsExpression(node) || ts.isNonNullExpression(node)) node = node.expression;
  if (ts.isArrayLiteralExpression(node) || ts.isObjectLiteralExpression(node) || ts.isNewExpression(node)) return true;
  if (ts.isBinaryExpression(node)) {
    const op = node.operatorToken.kind;
    if (op === ts.SyntaxKind.QuestionQuestionToken || op === ts.SyntaxKind.BarBarToken) return fresh(node.left) || fresh(node.right);
    return false;
  }
  if (ts.isConditionalExpression(node)) return fresh(node.whenTrue) || fresh(node.whenFalse);
  if (ts.isCallExpression(node) && ts.isPropertyAccessExpression(node.expression)) return NEW_EACH_TIME.has(node.expression.name.text);
  return false;
}

/** What a selector can return: its expression body, or every `return` in its block. */
function returned(fn: ts.ArrowFunction | ts.FunctionExpression): ts.Expression[] {
  if (!ts.isBlock(fn.body)) return [fn.body];
  const out: ts.Expression[] = [];
  const visit = (node: ts.Node) => {
    if (ts.isFunctionLike(node)) return; // a callback's own returns are not the selector's
    if (ts.isReturnStatement(node) && node.expression) out.push(node.expression);
    ts.forEachChild(node, visit);
  };
  ts.forEachChild(fn.body, visit);
  return out;
}

test("no store selector returns a new list or object each time", () => {
  const all = files(src);
  const stores = new Set<string>();
  for (const file of all) {
    for (const match of readFileSync(file, "utf8").matchAll(/const (use\w+) = create\b/g)) stores.add(match[1]);
  }
  assert.ok(stores.size > 10, `found only ${stores.size} stores`);

  const found: string[] = [];
  for (const file of all) {
    const source = ts.createSourceFile(file, readFileSync(file, "utf8"), ts.ScriptTarget.Latest, true);
    const visit = (node: ts.Node) => {
      if (ts.isCallExpression(node) && ts.isIdentifier(node.expression) && stores.has(node.expression.text)) {
        const selector = node.arguments[0];
        if (selector && (ts.isArrowFunction(selector) || ts.isFunctionExpression(selector)) && returned(selector).some(fresh)) {
          const { line } = source.getLineAndCharacterOfPosition(node.getStart());
          found.push(`${file.slice(src.length + 1)}:${line + 1}: ${node.getText().replace(/\s+/g, " ").slice(0, 120)}`);
        }
      }
      ts.forEachChild(node, visit);
    };
    visit(source);
  }
  assert.deepEqual(found, []);
});

test("the check finds a selector that would draw forever", () => {
  const selector = (text: string) => {
    const source = ts.createSourceFile("x.ts", `f(${text})`, ts.ScriptTarget.Latest, true);
    const call = (source.statements[0] as ts.ExpressionStatement).expression as ts.CallExpression;
    return returned(call.arguments[0] as ts.ArrowFunction).some(fresh);
  };
  assert.equal(selector("(s) => s.status?.connected ?? []"), true);
  assert.equal(selector("(s) => s.items.filter((i) => i.on)"), true);
  assert.equal(selector("(s) => ({ a: s.a })"), true);
  assert.equal(selector("(s) => { const at = s.t; return s.list.find((b) => b.at < at)?.id ?? null; }"), false);
  assert.equal(selector("(s) => s.items.filter((i) => i.on).length"), false);
  assert.equal(selector("(s) => s.status?.connected.length ?? 0"), false);
  assert.equal(selector("(s) => Object.values(s.exports).map((e) => e.state).join()"), false);
});
