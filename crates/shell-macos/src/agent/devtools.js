// This Source Code Form is subject to the terms of the Mozilla Public
// License, v. 2.0. If a copy of the MPL was not distributed with this
// file, You can obtain one at https://mozilla.org/MPL/2.0/.

// Web インスペクタの画面（窓なしでつないだもの）の中で動かす、エージェントの開発者向けツールの関数。
// インスペクタのプロトコルは WI.mainTarget の <Domain>Agent から送る。
// 通信のモックは、インスペクタの NetworkObserver の requestIntercepted を横取りし、
// エージェントの規則に合う要求にだけ応え、ほかはインスペクタ（利用者の Local Overrides など）に渡す。
(() => {
  if (window.__noctisDevtools) return;

  // 通信のモックの規則（{ id, url, regex, method, status, contentType, headers, body, block, hits }）
  const rules = [];
  let nextRule = 1;

  const base64 = (text) => {
    const bytes = new TextEncoder().encode(text);
    let binary = "";
    for (let i = 0; i < bytes.length; i += 0x8000) binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
    return btoa(binary);
  };

  const agentFor = (domain) => {
    const agent = WI.mainTarget?.[`${domain}Agent`];
    if (!agent) throw new Error(`unknown domain: ${domain}`);
    return agent;
  };

  const interception = (rule) => ({ url: rule.url, stage: "request", isRegex: true, caseSensitive: false });

  // 規則に合う要求に応える（合わなければ元の処理に渡す）
  const observer = WI.NetworkObserver.prototype;
  const original = observer.requestIntercepted;
  observer.requestIntercepted = function (requestId, request) {
    const rule = rules.find((r) => r.regex.test(request.url) && (!r.method || r.method === request.method));
    if (!rule) return original.call(this, requestId, request);
    rule.hits += 1;
    const agent = this._target.NetworkAgent;
    const answer = rule.block
      ? agent.interceptRequestWithError.invoke({ requestId, errorType: "General" })
      : agent.interceptRequestWithResponse.invoke({
        requestId,
        content: base64(rule.body),
        base64Encoded: true,
        mimeType: rule.contentType,
        status: rule.status,
        statusText: "",
        headers: { "Content-Type": rule.contentType, ...rule.headers },
      });
    // 応えられなかったら、ページが止まらないよう通信に流す
    answer.catch(() => agent.interceptContinue.invoke({ requestId, stage: "request" }).catch(() => {}));
  };

  const describe = (rule) => ({
    id: rule.id, url: rule.url, method: rule.method || undefined, hits: rule.hits,
    response: rule.block ? "blocked" : { status: rule.status, content_type: rule.contentType },
  });

  window.__noctisDevtools = {
    // 接続できているか（往復して確かめる）
    async ready() {
      if (!WI.mainTarget?.RuntimeAgent) return false;
      return WI.mainTarget.RuntimeAgent.evaluate.invoke({ expression: "1" }).then(() => true, () => false);
    },

    // インスペクタのプロトコルの命令をそのまま送る
    async command({ method, params }) {
      const [domain, name] = String(method).split(".");
      const agent = agentFor(domain);
      if (!name || typeof agent[name]?.invoke !== "function") throw new Error(`unknown command: ${method}`);
      return agent[name].invoke(params || {});
    },

    async addMock(spec) {
      let regex;
      try {
        regex = new RegExp(spec.url, "i");
      } catch (e) {
        throw new Error(`url is not a valid regular expression: ${e.message}`);
      }
      const rule = {
        id: `m${nextRule++}`, url: spec.url, regex, method: spec.method ? String(spec.method).toUpperCase() : null,
        status: spec.status ?? 200, contentType: spec.content_type || "application/json",
        headers: spec.headers || {}, body: spec.body ?? "", block: !!spec.block, hits: 0,
      };
      const agent = agentFor("Network");
      // インスペクタ（Local Overrides）が先に有効にしていることがある
      await agent.setInterceptionEnabled.invoke({ enabled: true }).catch(() => {});
      await agent.addInterception.invoke(interception(rule));
      rules.push(rule);
      return describe(rule);
    },

    async removeMock({ id }) {
      const index = rules.findIndex((r) => r.id === id);
      if (index < 0) throw new Error(`no mock ${id}`);
      const [rule] = rules.splice(index, 1);
      // 同じ URL の規則が残っていれば、横取りは続ける
      if (!rules.some((r) => r.url === rule.url)) {
        await agentFor("Network").removeInterception.invoke(interception(rule)).catch(() => {});
      }
      return { removed: id };
    },

    listMocks() {
      return rules.map(describe);
    },

    async clearMocks() {
      const urls = [...new Set(rules.map((r) => r.url))];
      rules.length = 0;
      for (const url of urls) {
        await agentFor("Network").removeInterception.invoke(interception({ url })).catch(() => {});
      }
      return { cleared: urls.length };
    },

    // つないでから記録した通信を HAR にする（filter を含む URL だけ）
    async har({ filter }) {
      const resources = [];
      for (const frame of WI.networkManager.frames) {
        if (frame.mainResource) resources.push(frame.mainResource);
        for (const resource of frame.resourceCollection) resources.push(resource);
      }
      const chosen = resources.filter((r) => !filter || String(r.url).includes(filter));
      const archive = await WI.HARBuilder.buildArchive(chosen);
      return { entries: chosen.length, har: JSON.stringify(archive, null, 1) };
    },

    // 外観（ライト・ダーク）と CSS のメディアを変える（null なら元に戻す）
    async appearance({ color_scheme, media }) {
      const page = agentFor("Page");
      if (color_scheme !== undefined) {
        const value = { light: "Light", dark: "Dark" }[color_scheme];
        if (typeof page.overrideUserPreference?.invoke === "function") {
          // prefers-color-scheme を上書きする（value を省くと元に戻る）
          const name = InspectorBackend.Enum?.Page?.UserPreferenceName?.PrefersColorScheme ?? "PrefersColorScheme";
          await page.overrideUserPreference.invoke(value ? { name, value } : { name });
        } else if (typeof page.setForcedAppearance?.invoke === "function") {
          await page.setForcedAppearance.invoke(value ? { appearance: value } : {});
        } else {
          throw new Error("this macOS cannot emulate the color scheme");
        }
      }
      if (media !== undefined) {
        if (typeof page.setEmulatedMedia?.invoke !== "function") throw new Error("this macOS cannot emulate CSS media");
        await page.setEmulatedMedia.invoke({ media: media || "" });
      }
      return true;
    },

    // エージェントが変えたものを元に戻す
    async reset() {
      await this.clearMocks();
      await this.appearance({ color_scheme: null, media: null }).catch(() => {});
      return true;
    },
  };
})();
