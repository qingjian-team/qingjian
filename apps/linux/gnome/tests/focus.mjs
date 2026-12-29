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

// IBus 通道：窗口上没有按键记录，由 Shell 的输入法代理证明正在替聚焦窗口收字
let proxying = false;
const ibusProofs = new FocusProofs(() => 1000, () => scope.global.display.focus_window, () => proxying);
const ibusSource = {frontend: 'ibus', bus: 'session-bus', sender: '', path: '',
    context: 'c'.repeat(32), epoch: '1', time: 0, code: 57, sym: 110, program: 'gnome-shell'};
assert.equal(ibusProofs.reserve(ibusSource, ':1.5'), null);
proxying = true;
const ibusProof = ibusProofs.commit(ibusProofs.reserve(ibusSource, ':1.5'), 0);
assert.ok(ibusProofs.valid(ibusProof));
assert.equal(ibusProofs.reserve({...ibusSource, code: 31, sym: 105}, ':1.5').proof, ibusProof);
ibusProofs.invalidate();
assert.equal(ibusProofs.valid(ibusProof), false);

// 同一窗口里接着打字，凭证仍有效；候选帧到时 Shell 已经收到下一个键，仍按这一帧自己的键认窗口
const fast = new FocusProofs(() => 1000, () => scope.global.display.focus_window);
assert.ok(fast.record(window, 100, 38));
assert.ok(fast.record(window, 130, 39));
assert.ok(fast.commit(fast.reserve(source, ':1.5'), 42));
