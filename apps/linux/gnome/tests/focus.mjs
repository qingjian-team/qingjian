//! 默认候选弹窗撤销时保留真实输入窗口的按键凭证。
import assert from 'node:assert/strict';
import fs from 'node:fs';
import vm from 'node:vm';
import {FocusProofs} from '../extension/identity.js';

function windowWithSignals() {
    const signals = new Map();
    return {
        connect(name, callback) {
            signals.set(name, callback);
            return name;
        },
        disconnect(name) { signals.delete(name); },
        get_pid() { return 42; },
        unmanage() { signals.get('unmanaged')(); },
    };
}

const window = windowWithSignals();
const popup = windowWithSignals();
const scope = {global: {display: {focus_window: window}}};
vm.createContext(scope);
vm.runInContext(fs.readFileSync(new URL('../extension/focus.js', import.meta.url), 'utf8')
    .replace(/^import .*;$/gm, '').replace('export class FocusTracker', 'globalThis.FocusTracker = class FocusTracker'), scope);

const tracker = Object.create(scope.FocusTracker.prototype);
const proofs = new FocusProofs(() => 1000, () => scope.global.display.focus_window);
Object.assign(tracker, {_windows: new Map(), proofs, _invalidated() {}});
tracker._observe(window);
tracker._observe(popup);
const source = {bus: 'a'.repeat(32), sender: ':1.7', path: '/org/freedesktop/portal/inputcontext/1',
    context: 'b'.repeat(32), epoch: '1', time: 100, code: 38};
assert.ok(proofs.record(window, source.time, source.code));
const claim = proofs.reserve(source, ':1.5');
assert.ok(claim);

popup.unmanage();
const proof = proofs.commit(claim, 42);
assert.ok(proofs.valid(proof));
window.unmanage();
assert.equal(proofs.valid(proof), false);

const ibusProofs = new FocusProofs(() => 1000, () => scope.global.display.focus_window);
const ibusSource = {frontend: 'ibus', bus: 'session-bus', sender: '', path: '',
    context: 'c'.repeat(32), epoch: '1', time: 0, code: 38, sym: 97, program: 'chrome'};
assert.ok(ibusProofs.record(window, 0, 38, 97));
const ibusClaim = ibusProofs.reserve(ibusSource, ':1.5');
assert.ok(ibusClaim);
assert.ok(ibusProofs.commit(ibusClaim, 42));
assert.equal(ibusProofs.reserve({...ibusSource, sym: 98}, ':1.5'), null);
