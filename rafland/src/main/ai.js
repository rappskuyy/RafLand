// AI coding integration: a localhost HTTP endpoint that Claude Code calls through "http" hooks,
// plus atomic install/uninstall of those hooks in ~/.claude/settings.json (with a one-time .rafland-backup).
const http = require('http');
const fs = require('fs');
const os = require('os');
const path = require('path');
const crypto = require('crypto');

const PORT = 47321;
const FAILSAFE_MS = 110 * 1000;
const MARK = 'rafland-hook';

class AIBridge {
  constructor({ tokenFile, onRequest, onNotify }) {
    this.tokenFile = tokenFile;
    this.onRequest = onRequest;   // (req) => void ; req = {id, agent, tool, input, cwd}
    this.onNotify = onNotify;     // ({agent, kind, message}) => void
    this.pending = new Map();
    this.token = this._loadToken();
    this.enabled = { claude: false };
  }
  _loadToken() {
    try { return fs.readFileSync(this.tokenFile, 'utf8').trim(); } catch {}
    const t = crypto.randomBytes(24).toString('hex');
    try { fs.mkdirSync(path.dirname(this.tokenFile), { recursive: true }); fs.writeFileSync(this.tokenFile, t); } catch {}
    return t;
  }
  start() {
    this.server = http.createServer((req, res) => this._handle(req, res));
    this.server.on('error', e => console.error('AI bridge:', e.message));
    this.server.listen(PORT, '127.0.0.1');
  }
  stop() {
    for (const p of this.pending.values()) p.finish(null);
    try { this.server && this.server.close(); } catch {}
  }
  _handle(req, res) {
    const url = new URL(req.url, 'http://127.0.0.1');
    const auth = req.headers['authorization'] || '';
    if (req.method !== 'POST' || auth !== 'Bearer ' + this.token) { res.writeHead(403); return res.end(); }
    let body = '';
    req.on('data', c => { body += c; if (body.length > 2e6) req.destroy(); });
    req.on('end', () => {
      let data = {}; try { data = JSON.parse(body || '{}'); } catch {}
      const agent = url.searchParams.get('agent') || 'claude';
      const event = data.hook_event_name || url.pathname.split('/').pop();
      const reply = obj => { res.writeHead(200, { 'Content-Type': 'application/json' }); res.end(obj ? JSON.stringify(obj) : ''); };

      if (!this.enabled[agent]) return reply(null);

      if (event === 'PermissionRequest') {
        const id = crypto.randomUUID();
        let done = false;
        const finish = decision => {
          if (done) return; done = true;
          clearTimeout(timer); this.pending.delete(id);
          // No decision (timeout, island closed): reply empty so Claude Code shows its normal prompt.
          if (!decision) return reply(null);
          reply({ hookSpecificOutput: { hookEventName: 'PermissionRequest', decision:
            decision === 'allow' ? { behavior: 'allow' } : { behavior: 'deny', message: 'Ditolak pengguna lewat rafLand.' } } });
        };
        const timer = setTimeout(() => { finish(null); this.onNotify({ agent, kind: 'timeout', id }); }, FAILSAFE_MS);
        // the request stream closes as soon as its body is read; only the response closing early means Claude Code gave up
        res.on('close', () => { if (!done && !res.writableEnded) { done = true; clearTimeout(timer); this.pending.delete(id); this.onNotify({ agent, kind: 'cancel', id }); } });
        this.pending.set(id, { finish });
        this.onRequest({ id, agent, tool: data.tool_name, input: data.tool_input, cwd: data.cwd, expires: Date.now() + FAILSAFE_MS });
        return;
      }
      if (event === 'Stop') { this.onNotify({ agent, kind: 'done', message: 'Selesai bekerja, menunggu giliranmu', cwd: data.cwd }); return reply(null); }
      if (event === 'Notification') {
        if (data.notification_type === 'idle_prompt' || data.notification_type === 'agent_needs_input')
          this.onNotify({ agent, kind: 'idle', message: data.message || 'Menunggu input', cwd: data.cwd });
        return reply(null);
      }
      reply(null);
    });
  }
  decide(id, decision) { const p = this.pending.get(id); if (p) p.finish(decision); }

  // ---------- Claude Code settings.json ----------
  static claudeSettingsPath() { return path.join(os.homedir(), '.claude', 'settings.json'); }
  _hookEntries() {
    const h = { type: 'http', headers: { Authorization: 'Bearer ' + this.token } };
    const url = ev => `http://127.0.0.1:${PORT}/hook/${ev}?agent=claude&src=${MARK}`;
    return {
      PermissionRequest: { matcher: '*', hooks: [{ ...h, url: url('PermissionRequest'), timeout: 120 }] },
      Stop: { hooks: [{ ...h, url: url('Stop'), timeout: 5 }] },
      Notification: { matcher: 'idle_prompt|agent_needs_input', hooks: [{ ...h, url: url('Notification'), timeout: 5 }] }
    };
  }
  static _isOurs(group) { return (group.hooks || []).some(x => (x.url || '').includes(MARK)); }
  _readJSON(file) { try { return JSON.parse(fs.readFileSync(file, 'utf8')); } catch (e) { if (e.code === 'ENOENT') return {}; throw e; } }
  _writeAtomic(file, obj) {
    fs.mkdirSync(path.dirname(file), { recursive: true });
    const tmp = file + '.rafland-tmp';
    fs.writeFileSync(tmp, JSON.stringify(obj, null, 2));
    fs.renameSync(tmp, file);
  }
  installClaude() {
    const file = AIBridge.claudeSettingsPath();
    const backup = file + '.rafland-backup';
    if (fs.existsSync(file) && !fs.existsSync(backup)) fs.copyFileSync(file, backup);
    const cfg = this._readJSON(file);           // throws on invalid JSON: we never overwrite a file we can't parse
    cfg.hooks = cfg.hooks || {};
    for (const [ev, group] of Object.entries(this._hookEntries())) {
      const list = (cfg.hooks[ev] || []).filter(g => !AIBridge._isOurs(g));
      list.push(group); cfg.hooks[ev] = list;
    }
    this._writeAtomic(file, cfg);
    this.enabled.claude = true;
  }
  uninstallClaude() {
    this.enabled.claude = false;
    const file = AIBridge.claudeSettingsPath();
    if (!fs.existsSync(file)) return;
    const cfg = this._readJSON(file);
    if (!cfg.hooks) return;
    for (const ev of Object.keys(cfg.hooks)) {
      cfg.hooks[ev] = (cfg.hooks[ev] || []).filter(g => !AIBridge._isOurs(g));
      if (!cfg.hooks[ev].length) delete cfg.hooks[ev];
    }
    if (!Object.keys(cfg.hooks).length) delete cfg.hooks;
    this._writeAtomic(file, cfg);
  }
  claudeInstalled() {
    try { const cfg = this._readJSON(AIBridge.claudeSettingsPath()); return Object.values(cfg.hooks || {}).some(l => (l || []).some(AIBridge._isOurs)); } catch { return false; }
  }
}
module.exports = AIBridge;
