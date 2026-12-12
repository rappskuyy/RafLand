// Tiny JSON store with atomic writes (write temp file, then rename).
const fs = require('fs');
const path = require('path');

class Store {
  constructor(file, defaults) {
    this.file = file;
    this.defaults = defaults;
    this.data = { ...defaults };
    try {
      const raw = JSON.parse(fs.readFileSync(file, 'utf8'));
      this.data = { ...defaults, ...raw };
    } catch { /* first run or unreadable: keep defaults */ }
    this._t = null;
  }
  get(k) { return k ? this.data[k] : { ...this.data }; }
  set(patch) {
    Object.assign(this.data, patch);
    clearTimeout(this._t);
    this._t = setTimeout(() => this.flush(), 250);
    return this.data;
  }
  flush() {
    try {
      fs.mkdirSync(path.dirname(this.file), { recursive: true });
      const tmp = this.file + '.tmp';
      fs.writeFileSync(tmp, JSON.stringify(this.data, null, 2));
      fs.renameSync(tmp, this.file);
    } catch (e) { console.error('store write failed', e); }
  }
  reset() { this.data = { ...this.defaults }; this.flush(); return this.data; }
}
module.exports = Store;
