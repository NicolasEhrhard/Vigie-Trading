import { test } from "node:test";
import assert from "node:assert/strict";
import { purchaseRoom, simulate } from "../src/simulation.ts";
import { compareAmounts, project } from "../src/simulationOutlook.ts";

test("12 months uses returns for history and absolute targets for analysts", () => {
  const past = { years: 10, downInTen: 2, low: {changePct:-10.15}, mid:{changePct:27.04}, high:{changePct:73.73} };
  const analysts = { count:55, low:{price:277.26}, mid:{price:362.74}, high:{price:462.11} };
  const [history, targets] = project(100, 250.85, {currency:"EUR", price:251, past, analysts});
  assert.deepEqual(history.cases.map(c => c.value.toFixed(2)), ["89.85", "127.04", "173.73"]);
  assert.equal(targets.cases[1].value.toFixed(2), "144.60");
  assert.equal(project(100, 250, {currency:"USD", past, analysts}).length, 1);
  assert.deepEqual(project(100, 250, null), []);
});

test("comparison keeps cash in the total and reverses the exposure for sales", () => {
  assert.deepEqual(compareAmounts(100, true, 27.04).map(c => c.value.toFixed(2)), ["100.00","113.52","127.04"]);
  assert.deepEqual(compareAmounts(100, false, -20).map(c => c.value), [80,90,100]);
  assert.deepEqual(compareAmounts(100, true, 0).map(c => c.value), [100,100,100]);
});

const base = { price: 100, qty: 8, pru: 75, direct: 800, invested: 8800, cash: 1200, limit: 10 };

test("maximum respects cash, denominator and cent rounding", () => {
  assert.equal(purchaseRoom(base), 200);
  assert.equal(purchaseRoom({ ...base, cash: undefined }), 88.88);
  assert.equal(purchaseRoom({ ...base, cash: 30 }), 30);
  assert.equal(purchaseRoom({ ...base, limit: 5 }), 0);
});

test("cash already included, increase above cap, alternate at cap", () => {
  const x = simulate(base, "add", 500, "eur");
  assert.equal(x.before, 8);
  assert.equal(x.after, 13);
  assert.equal(x.afterCash, 700);
  assert.equal(x.afterQty, 13);
  assert.equal(x.afterPru, 1100 / 13);
  assert.ok(x.over);
  assert.ok(!simulate(base, "add", 2, "qty").over);
  assert.ok(simulate(base, "add", 1300, "eur").shortage);
});

test("opening without known cash increases invested capital", () => {
  const x = simulate({ ...base, qty: 0, direct: 0, pru: 0, cash: undefined }, "open", 1200, "eur");
  assert.equal(x.afterPru, 100);
  assert.equal(x.afterCash, undefined);
  assert.equal(x.after, 12);
});

test("partial sale keeps PRU, closing one account leaves the other", () => {
  const x = simulate(base, "reduce", 2.5, "qty");
  assert.equal(x.afterPru, 75);
  assert.equal(x.realized, 62.5);
  assert.equal(x.afterCash, 1450);
  const closed = simulate({ ...base, direct: 1200 }, "close", 0, "eur");
  assert.equal(closed.after, 4);
  assert.equal(closed.afterQty, 0);
  assert.equal(closed.afterPru, undefined);
  assert.equal(closed.realized, 200);
});

test("closing the last line, missing PRU and invalid inputs", () => {
  const x = simulate({ ...base, invested: 800, cash: undefined, pru: 0 }, "close", 0, "eur");
  assert.equal(x.after, 0);
  assert.equal(x.realized, undefined);
  for (const n of [-1, 0, NaN, Infinity, 8, 9]) assert.throws(() => simulate(base, "reduce", n, "qty"));
  for (const bad of [{ price: 0 }, { limit: 101 }, { cash: -1 }])
    assert.throws(() => simulate({ ...base, ...bad }, "add", 100, "eur"));
});
