// Generated from crates/shell-macos/js by `pnpm build`. Do not edit.
var noctisMain = (function() {
	// src/page/login.ts
	const USER_TYPES = /* @__PURE__ */ new Set([
		"text",
		"email",
		"tel",
		""
	]);
	const visible = (el) => {
		const r = el.getBoundingClientRect();
		return r.width > 0 && r.height > 0 && getComputedStyle(el).visibility !== "hidden";
	};
	const usable = (el) => !el.disabled && !el.readOnly && visible(el);
	const passwordField = () => {
		const focused = document.activeElement;
		if (focused instanceof HTMLInputElement && focused.type === "password" && usable(focused)) return focused;
		return [...document.querySelectorAll("input[type=password]")].find(usable);
	};
	/** The field marked as the user name, otherwise the last text-like field before the password. */
	const userField = (password) => {
		const inputs = [...(password.form ?? document).querySelectorAll("input")].filter((el) => USER_TYPES.has(el.getAttribute("type") ?? "") && usable(el));
		const marked = inputs.find((el) => /\b(username|email)\b/.test(el.autocomplete));
		if (marked) return marked;
		return inputs.filter((el) => el.compareDocumentPosition(password) & Node.DOCUMENT_POSITION_FOLLOWING).at(-1);
	};
	/** Sets the value the way typing does, so frameworks that track the value see the change. */
	const setValue = (el, value) => {
		const setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")?.set;
		el.focus();
		if (setter) setter.call(el, value);
		else el.value = value;
		el.dispatchEvent(new InputEvent("input", {
			bubbles: true,
			inputType: "insertReplacementText"
		}));
		el.dispatchEvent(new Event("change", { bubbles: true }));
	};
	const fillLogin = (userName, password) => {
		const passwordInput = passwordField();
		if (!passwordInput) return false;
		const userInput = userName ? userField(passwordInput) : void 0;
		if (userInput) setValue(userInput, userName);
		setValue(passwordInput, password);
		return true;
	};
	return fillLogin;
})();
