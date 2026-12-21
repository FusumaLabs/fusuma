// Small CDP transport; the browser is launched and owned by web-host.mjs.
export class Protocol {
  constructor(ws) {
    this.ws = ws; this.id = 0; this.pending = new Map(); this.errors = [];
    ws.addEventListener('message', event => {
      const message = JSON.parse(event.data);
      if (message.id) {
        const task = this.pending.get(message.id);
        if (!task) return;
        this.pending.delete(message.id); clearTimeout(task.timer);
        if (message.error) task.reject(new Error(message.error.message)); else task.resolve(message.result);
      } else if (message.method === 'Runtime.exceptionThrown') {
        this.errors.push(message.params.exceptionDetails.text || 'uncaught browser exception');
      } else if (message.method === 'Runtime.consoleAPICalled' && message.params.type === 'error') {
        this.errors.push(message.params.args.map(a => a.value ?? a.description ?? '').join(' '));
      }
    });
    ws.addEventListener('close', () => {
      for (const task of this.pending.values()) { clearTimeout(task.timer); task.reject(new Error('Chromium connection closed')); }
      this.pending.clear();
    });
  }
  call(method, params = {}, sessionId, timeout = 20000) {
    const id = ++this.id;
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => { this.pending.delete(id); reject(new Error(`CDP timeout: ${method}`)); }, timeout);
      this.pending.set(id, {resolve, reject, timer});
      try { this.ws.send(JSON.stringify({id, method, params, ...(sessionId ? {sessionId} : {})})); }
      catch (error) { clearTimeout(timer); this.pending.delete(id); reject(error); }
    });
  }
  async evaluate(session, expression, timeout = 20000) {
    const value = await this.call('Runtime.evaluate', {expression, awaitPromise: true, returnByValue: true}, session, timeout);
    if (value.exceptionDetails) throw new Error(value.exceptionDetails.exception?.description || value.exceptionDetails.text);
    return value.result.value;
  }
}
