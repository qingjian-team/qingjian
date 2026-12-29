//! 短命按键证据签发可撤销窗口凭证；单调时间负责期限，uint32 时间只作匹配。
export class FocusProofs {
    /// `proxying`：Shell 的输入法代理此刻是不是在替聚焦窗口收字（IBus 通道）。
    constructor(now, focused, proxying = () => false) {
        this._now = now;
        this._focused = focused;
        this._proxying = proxying;
        this._epoch = 0;
        this._history = [];
        this._proof = null;
    }

    invalidate() {
        ++this._epoch;
        this._proof = null;
        // 消费墓碑保留到 TTL，不能因 Hide/Owner 更换而再次签发。
        this.prune();
    }

    prune() {
        const now = this._now();
        this._history = this._history.filter(item => now - item.received <= 500000);
        if (this._proof && now >= this._proof.expires) this._proof = null;
    }

    record(window, time, code) {
        this.prune();
        if (window !== this._focused() || !Number.isInteger(time) || time < 0 || time > 0xffffffff ||
            !Number.isInteger(code) || code <= 0 || code > 0xffff) return false;
        const duplicates = this._history.filter(item => item.time === time && item.code === code);
        for (const item of duplicates) item.ambiguous = true;
        const entry = {window, time, code, epoch: this._epoch,
            received: this._now(), consumed: false, ambiguous: duplicates.length > 0};
        this._history.push(entry);
        this._history = this._history.slice(-32);
        return true;
    }

    _source(source) {
        const {bus, sender, path, context, epoch, program} = source;
        const frontend = source.frontend ?? 'dbus';
        if (!/^[a-f0-9]{32}$/.test(context) || !/^[1-9][0-9]{0,19}$/.test(epoch) ||
            BigInt(epoch) > 18446744073709551615n) return null;
        if (frontend === 'dbus') {
            if (!/^[a-f0-9]{32}$/.test(bus) || !/^:[0-9]+\.[0-9]+$/.test(sender) ||
                !/^\/org\/freedesktop\/portal\/inputcontext\/[0-9]+$/.test(path)) return null;
            return JSON.stringify(['dbus', bus, sender, path, context, epoch]);
        }
        if (frontend === 'ibus') {
            if (typeof program !== 'string' || program.length > 256) return null;
            return JSON.stringify(['ibus', context, epoch, program]);
        }
        return null;
    }

    reserve(source, owner) {
        this.prune();
        const key = this._source(source);
        if (!key) return null;
        if (this.valid(this._proof) && this._proof.source === key && this._proof.owner === owner)
            return {proof: this._proof, owner, source: key, proxied: source.frontend === 'ibus'};
        if (source.frontend === 'ibus') {
            // 这条通道的按键被 Shell 的输入法代理先收走，窗口上留不下记录；代理本身就知道在替谁收字
            if (!this._proxying() || !this._focused()) return null;
            const entry = {window: this._focused(), epoch: this._epoch, received: this._now()};
            return {entry, owner, source: key, proxied: true};
        }
        // 打得快时 Shell 已经收到后面的键，候选帧还是前一个键的：在短期记录里找，不要求是最后一个
        const entry = this._history.findLast(item => item.window === this._focused() &&
            item.epoch === this._epoch && item.time === source.time && item.code === source.code);
        if (!entry || entry.issued || entry.ambiguous) return null;
        if (entry.consumed) return entry.claim?.source === key && entry.claim.owner === owner ? entry.claim : null;
        entry.consumed = true;
        entry.claim = {entry, owner, source: key};
        return entry.claim;
    }

    /// `pid` 是发送方的进程号；IBus 通道由 Shell 代理，没有发送方可查。
    commit(claim, pid) {
        const window = claim?.proof?.window ?? claim?.entry?.window;
        if (!window || (claim.proxied !== true && !(pid > 0 && pid === window.get_pid()))) return null;
        if (claim.proof) return this.valid(claim.proof) ? claim.proof : null;
        const entry = claim.entry;
        if (entry.issued || entry.ambiguous || entry.epoch !== this._epoch ||
            entry.window !== this._focused() || this._now() - entry.received > 500000) return null;
        // 凭证不保留键码和时间；只要代次仍有效，cursor-only 更新可续用窗口身份。
        this._proof = {window: entry.window, epoch: entry.epoch,
            source: claim.source, owner: claim.owner, expires: this._now() + 500000};
        entry.issued = true;
        entry.claim = null;
        return this._proof;
    }

    valid(proof) {
        return Boolean(proof && proof === this._proof && proof.window === this._focused() &&
            proof.epoch === this._epoch && this._now() < proof.expires);
    }

    renew(proof) {
        if (!this.valid(proof)) return false;
        proof.expires = this._now() + 500000;
        return true;
    }
}
