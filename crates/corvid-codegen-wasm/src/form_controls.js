// This module is loaded by interactive pages, including pages with no Wasm exports.
for (const element of document.querySelectorAll("time[data-corvid-local-date], data[data-corvid-unit]")) {
  const language = element.closest("[lang]")?.lang || undefined;
  try {
    if (element instanceof HTMLTimeElement) {
      const iso = element.dateTime;
      if (!/^\d{4}-\d{2}-\d{2}$/.test(iso)) continue;
      const date = new Date(iso + "T00:00:00Z");
      if (date.toISOString().slice(0, 10) !== iso) continue;
      element.textContent = new Intl.DateTimeFormat(language, {
        dateStyle: "long", timeZone: "UTC"
      }).format(date);
    } else {
      const format = new Intl.NumberFormat(language, {
        style: "unit", unit: element.dataset.corvidUnit, unitDisplay: "long"
      });
      element.textContent = format.format(BigInt(element.value));
    }
  } catch (error) {
    // Keep the author's fallback for invalid language tags, units or dates.
    if (!(error instanceof RangeError)) throw error;
  }
}

if (!customElements.get("corvid-combobox")) {
  customElements.define("corvid-combobox", class extends HTMLElement {
    #listeners;

    connectedCallback() {
      queueMicrotask(() => {
        if (!this.isConnected || this.#listeners) return;
        const field = this.querySelector("input");
        const list = this.querySelector('[role="listbox"]');
        const alert = this.querySelector('[role="alert"]');
        if (!field || !list || !alert) return;
        this.#listeners = new AbortController();
        const listeners = {signal: this.#listeners.signal};
        const options = Array.from(list.children);
        let active;
        let composing = false;
        function highlight(option) {
          active?.setAttribute("aria-selected", "false");
          active = option;
          if (active) {
            active.setAttribute("aria-selected", "true");
            field.setAttribute("aria-activedescendant", active.id);
            active.scrollIntoView({block: "nearest"});
          } else field.removeAttribute("aria-activedescendant");
        }
        function expand(open) {
          highlight(null);
          list.hidden = !open;
          field.setAttribute("aria-expanded", String(open));
        }
        function filter() {
          const prefix = field.value.toLocaleLowerCase();
          for (const option of options) {
            option.hidden = !option.textContent.toLocaleLowerCase().startsWith(prefix);
          }
          expand(options.some(option => !option.hidden));
        }
        function choose(option) {
          field.value = option.textContent;
          field.dispatchEvent(new Event("input", {bubbles: true}));
          expand(false);
          field.dispatchEvent(new Event("change", {bubbles: true}));
        }
        field.addEventListener("compositionstart", () => { composing = true; expand(false); }, listeners);
        field.addEventListener("compositionend", () => { composing = false; filter(); }, listeners);
        field.addEventListener("invalid", () => {
          field.setAttribute("aria-invalid", "true");
          alert.textContent = field.validationMessage;
        }, listeners);
        field.addEventListener("input", event => {
          if (field.validity.valid) {
            field.removeAttribute("aria-invalid");
            alert.textContent = "";
          }
          if (!composing && !event.isComposing) filter();
        }, listeners);
        field.addEventListener("click", filter, listeners);
        field.addEventListener("blur", () => expand(false), listeners);
        field.addEventListener("keydown", event => {
          if (composing || event.isComposing || event.defaultPrevented) return;
          if (event.key === "ArrowDown" || event.key === "ArrowUp") {
            if (list.hidden) filter();
            const visible = options.filter(option => !option.hidden);
            if (!visible.length) return;
            const index = visible.indexOf(active);
            const next = event.key === "ArrowDown" ? (index + 1) % visible.length :
              (index <= 0 ? visible.length - 1 : index - 1);
            highlight(visible[next]);
          } else if (event.key === "Enter" && active) {
            choose(active);
          } else if (event.key === "Escape" && !list.hidden) {
            expand(false);
          } else return;
          event.preventDefault();
        }, listeners);
        list.addEventListener("pointerdown", event => event.preventDefault(), listeners);
        list.addEventListener("click", event => {
          if (options.includes(event.target) && !event.target.hidden) choose(event.target);
        }, listeners);
        expand(false);
      });
    }

    disconnectedCallback() {
      this.#listeners?.abort();
      this.#listeners = undefined;
    }
  });
}

for (const label of document.querySelectorAll("label[data-corvid-file-drop]")) {
  label.addEventListener("dragover", event => {
    if (event.dataTransfer?.types.includes("Files")) event.preventDefault();
  });
  label.addEventListener("drop", event => {
    if (!event.dataTransfer?.files.length || label.control.disabled || event.defaultPrevented) return;
    event.preventDefault();
    label.control.files = event.dataTransfer.files;
    label.control.dispatchEvent(new Event("input", {bubbles: true}));
    label.control.dispatchEvent(new Event("change", {bubbles: true}));
  });
}

if (!customElements.get("corvid-owned-element")) {
  customElements.define("corvid-owned-element", class extends HTMLElement {
    #waitingFor;
    #mount;
    #release;

    connectedCallback() {
      queueMicrotask(() => this.mountElement());
    }

    async mountElement() {
      if (!this.isConnected || this.#mount) return;
      const element = this.firstElementChild;
      const alert = this.lastElementChild;
      if (!element || !alert) return;
      if (element.localName.includes("-") && !customElements.get(element.localName)) {
        if (this.#waitingFor !== element.localName) {
          this.#waitingFor = element.localName;
          customElements.whenDefined(element.localName).then(retryElementMount(new WeakRef(this)));
        }
        return;
      }
      const mount = {};
      this.#mount = mount;
      try {
        if (typeof instantiate !== "function") throw Error("Build the browser lifecycle callbacks in src/events.cor.");
        // The Wasm loader requests only tool imports declared by the Corvid module.
        const methods = new Proxy(Object.create(null), {
          get: (_, name) => (...args) => element[name](...args),
        });
        const callbacks = await instantiate({tools: methods});
        if (this.#mount !== mount) return;
        const acquire = callbacks[this.dataset.mount];
        const release = callbacks[this.dataset.release];
        if (typeof acquire !== "function" || typeof release !== "function") {
          throw Error("The owned element needs both browser lifecycle callbacks.");
        }
        this.#release = release;
        alert.textContent = "";
        acquire();
      } catch (error) {
        if (this.#mount !== mount) return;
        this.#dispose();
        alert.textContent = error.message;
      }
    }

    #dispose() {
      const release = this.#release;
      this.#release = undefined;
      try { release?.(); }
      catch (error) { this.lastElementChild.textContent = error.message; }
    }

    disconnectedCallback() {
      this.#mount = undefined;
      this.#dispose();
    }
  });
}

function retryElementMount(owner) {
  return () => owner.deref()?.mountElement();
}

if (!customElements.get("corvid-portal")) {
  customElements.define("corvid-portal", class extends HTMLElement {
    #content;

    connectedCallback() {
      // Let the caller finish inserting its children and the destination.
      queueMicrotask(() => {
        if (!this.isConnected || this.#content) return;
        const target = this.getRootNode().getElementById(this.dataset.targetId);
        const content = this.firstElementChild;
        if (!target?.hasAttribute("data-corvid-portal-target") || !content || this.contains(target)) return;
        this.#content = content;
        target.append(content);
      });
    }

    disconnectedCallback() {
      if (!this.#content) return;
      this.append(this.#content);
      this.#content = undefined;
    }
  });
}

for (const select of document.querySelectorAll("select[data-corvid-submit-change]")) {
  select.addEventListener("change", () => select.form.requestSubmit());
}

// A missing optional module can leave whenDefined pending for the life of the page.
function connectWhenDefined(bindingRef) {
  return () => bindingRef.deref()?.connectField();
}

if (!customElements.get("corvid-field-binding")) {
  customElements.define("corvid-field-binding", class extends HTMLElement {
    #listeners;
    #waitingFor;

    connectedCallback() {
      queueMicrotask(() => this.connectField());
    }

    connectField() {
      if (!this.isConnected || this.#listeners) return;
      const binding = this.parentElement;
      const slot = binding?.querySelector(":scope > [data-corvid-component]");
      const component = slot?.firstElementChild;
      const field = binding?.querySelector("input, select, textarea");
      if (!field || !component || !component.localName.includes("-")) return;
      if (!customElements.get(component.localName)) {
        if (this.#waitingFor !== component.localName) {
          this.#waitingFor = component.localName;
          customElements.whenDefined(component.localName).then(connectWhenDefined(new WeakRef(this)));
        }
        return;
      }
      if (!("value" in component)) return;
      this.#listeners = new AbortController();
      const options = { signal: this.#listeners.signal };
      const sync = () => {
        if (!options.signal.aborted && component.value !== field.value) component.value = field.value;
      };
      field.addEventListener("input", sync, options);
      field.addEventListener("change", sync, options);
      field.form?.addEventListener("reset", () => queueMicrotask(sync), options);
      component.addEventListener("change", () => {
        if (field.value === component.value) return;
        field.value = component.value;
        field.dispatchEvent(new Event("input", { bubbles: true }));
        field.dispatchEvent(new Event("change", { bubbles: true }));
      }, options);
      slot.hidden = false;
      sync();
    }

    disconnectedCallback() {
      this.#listeners?.abort();
      this.#listeners = undefined;
    }
  });
}

// Previously rendered views may predate the lifecycle element.
for (const binding of document.querySelectorAll("[data-corvid-bind-field]")) {
  if (!binding.querySelector(":scope > corvid-field-binding")) {
    const lifecycle = document.createElement("corvid-field-binding");
    lifecycle.hidden = true;
    binding.append(lifecycle);
  }
}

for (const form of document.querySelectorAll("form[data-corvid-receipt]")) {
  form.addEventListener("submit", event => {
    if (!event.agentInvoked) return;
    event.preventDefault();
    const send = async () => {
      const response = await fetch(form.action, {method: "POST", body: new URLSearchParams(new FormData(form))});
      const body = await response.text();
      const receipt = response.headers.get("content-type")?.includes("text/html")
        ? new DOMParser().parseFromString(body, "text/html").body.textContent.trim()
        : body;
      if (!response.ok) throw Error(receipt || response.statusText);
      form.querySelector("output[role=status]").textContent = receipt;
      return receipt;
    };
    event.respondWith(send());
  });
}

for (const form of document.querySelectorAll("form[data-corvid-selection]")) {
  const fields = Array.from(form.querySelectorAll('input[type="range"][name]'));
  const preview = form.querySelector(":scope > [data-corvid-preview]");
  const alert = form.querySelector(":scope > [role=alert]");
  const owner = form.parentElement;
  const properties = Object.create(null);
  for (const field of fields) {
    properties[field.name] = {type: "integer", minimum: Number(field.min), maximum: Number(field.max)};
  }
  if (!fields.length || Object.keys(properties).length !== fields.length) {
    alert.textContent = "A selection needs sliders with distinct names.";
    continue;
  }
  const read = () => Object.fromEntries(fields.map(field => [field.name, field.valueAsNumber]));
  let committed = read();
  let revision = 0;
  async function select(values) {
    if (!form.isConnected || fields.some(f => f.matches(":disabled"))) throw Error("Selection is unavailable.");
    if (!values || Array.isArray(values) || typeof values !== "object" ||
        Object.keys(values).length !== fields.length) throw Error("Expected all selection fields.");
    for (const field of fields) {
      const value = values[field.name];
      if (!Object.hasOwn(values, field.name) || !Number.isSafeInteger(value) ||
          value < Number(field.min) || value > Number(field.max)) throw Error("Invalid " + field.name + ".");
    }
    const action = new URL(form.action);
    if (action.origin !== location.origin) throw Error("Expected a same-origin selection route.");
    const next = Object.fromEntries(fields.map(field => [field.name, values[field.name]]));
    const current = ++revision;
    for (const field of fields) field.valueAsNumber = next[field.name];
    try {
      const response = await fetch(action, {method: "POST", body: new URLSearchParams(next), redirect: "error"});
      if (!response.ok || !response.headers.get("content-type")?.includes("text/html")) {
        throw Error("Could not update selection (" + response.status + ").");
      }
      const html = await response.text();
      if (current !== revision || !form.isConnected) throw Error("Selection was superseded.");
      const template = document.createElement("template");
      template.innerHTML = html;
      preview.replaceChildren(template.content);
      committed = next;
      alert.textContent = "";
      return preview.textContent.trim();
    } catch (error) {
      if (current === revision && form.isConnected) {
        for (const field of fields) field.valueAsNumber = committed[field.name];
        alert.textContent = error.message;
      }
      throw error;
    }
  }
  function update() { select(read()).catch(() => {}); }
  form.addEventListener("change", event => { if (fields.includes(event.target)) update(); });
  form.addEventListener("submit", event => { event.preventDefault(); update(); });
  form.querySelector(':scope > button[type="submit"]').hidden = true;
  if (owner.hasAttribute("data-corvid-selection-owner") && document.modelContext?.registerTool) {
    Promise.resolve().then(() => document.modelContext.registerTool({
      name: owner.dataset.corvidTool, description: owner.dataset.corvidDescription,
      inputSchema: {type: "object", properties, required: Object.keys(properties), additionalProperties: false},
      execute: select,
    })).catch(error => { alert.textContent = error.message; });
  }
}

for (const list of document.querySelectorAll("[data-browser-rows]")) bindKeyedList(list, bindLocalSelection);

// Each mounted record owns its value and bindings. Only initialization reads the schema markup.
for (const region of document.querySelectorAll("[data-local-selection]")) {
  const alert = region.querySelector(":scope > [role=alert]");
  try {
    bindLocalSelection(region);
  } catch (error) {
    alert.textContent = error.message;
  }
}

// A field's JSON schema names one type, or a type and "null" for an
// optional field, which may hold nothing. Its other keys describe the
// value when there is one.
function fieldType(spec) {
  return Array.isArray(spec.type) ? spec.type.find(type => type !== "null") : spec.type;
}

function fieldIsOptional(spec) {
  return Array.isArray(spec.type) && spec.type.includes("null");
}

// Whether `value` is one the field described by `spec` holds: what the
// server's check of the same field admits, written from the same schema.
function fieldAdmits(spec, value) {
  if (value === null) return fieldIsOptional(spec);
  const type = fieldType(spec);
  if (type === "integer") {
    return Number.isSafeInteger(value) && value >= spec.minimum && value <= spec.maximum;
  }
  if (type === "boolean") return typeof value === "boolean";
  if (type !== "string" || typeof value !== "string") return false;
  const length = Array.from(value).length;
  return (!spec.enum || spec.enum.includes(value)) &&
    length >= (spec.minLength ?? 0) && length <= (spec.maxLength ?? Infinity);
}

// The control a field is edited with. An optional field's control may be
// left empty, and is never required: a whole number is a number field,
// a truth or a choice a list whose first option is empty.
function fieldControl(spec) {
  const type = fieldType(spec);
  const optional = fieldIsOptional(spec);
  if (spec.enum || (type === "boolean" && optional)) {
    const control = document.createElement("select");
    if (optional) control.add(new Option("", ""));
    for (const value of spec.enum ?? [true, false]) {
      if (value !== null) control.add(new Option(String(value), String(value)));
    }
    return control;
  }
  if (type === "string") {
    const control = document.createElement("textarea");
    control.rows = 1;
    return control;
  }
  const control = document.createElement("input");
  control.type = type === "boolean" ? "checkbox" : optional ? "number" : "range";
  if (control.type === "number") control.step = "1";
  return control;
}

// The value a person's edit of `control` gives its field. An optional
// field's empty control holds nothing, `null`, as a posted form's empty
// control is `None`.
//
// Text that is no number yet, such as `-` or `1e`, is not an empty control,
// though the browser gives both the same empty value. It is no value of the
// field, so it is refused, and the last value is kept.
function controlValue(control, spec) {
  if (control.validity.badInput) return undefined;
  if (control.type === "checkbox") return control.checked;
  if (fieldIsOptional(spec) && control.value === "") return null;
  const type = fieldType(spec);
  if (type === "boolean") return control.value === "true";
  if (type === "integer") return control.type === "range" ? control.valueAsNumber : Number(control.value);
  return control.value;
}

function bindLocalSelection(region) {
  const members = Array.from(region.querySelectorAll(":scope > [data-field]"));
  const initial = Object.create(null);
  const properties = Object.create(null);
  for (const {dataset} of members) {
    const {field, min, max, value} = dataset;
    const minimum = Number(min), maximum = Number(max);
    if (Object.hasOwn(initial, field) || !Number.isSafeInteger(minimum) ||
        !Number.isSafeInteger(maximum) || minimum > maximum) throw Error("Invalid record field: " + field);
    properties[field] = {type: "integer", minimum, maximum};
    initial[field] = Number(value);
  }
  const refusals = Object.create(null);
  for (const node of region.querySelectorAll(":scope > [data-record-field]")) {
    const {name, schema, value, label, refused} = JSON.parse(node.dataset.recordField);
    if (Object.hasOwn(initial, name)) throw Error("Duplicate record field: " + name);
    properties[name] = schema;
    initial[name] = value;
    if (refused) refusals[name] = (label ? label + ": " : "") + refused;
  }
  const names = Object.keys(initial);
  const owned = selector => Array.from(region.querySelectorAll(selector))
    .filter(node => node.closest("[data-local-selection]") === region);
  for (const slot of owned("[data-local-field]")) {
    const name = slot.dataset.localField;
    const spec = properties[name];
    if (!spec) throw Error("Unknown record field: " + name);
    const control = fieldControl(spec);
    control.name = name;
    control.disabled = true;
    slot.replaceWith(control);
  }
  const groups = owned("[data-choice-group]");
  for (const group of groups) {
    const field = group.dataset.choiceGroup;
    const options = properties[field]?.enum;
    if (!options) throw Error("A segmented choice needs a choice field: " + field);
    // The compiler refuses this binding too; a radio group has no way to
    // choose nothing yet.
    if (fieldIsOptional(properties[field])) throw Error("A segmented choice cannot hold an optional field yet: " + field);
    // A distinct native radio group for every mounted instance.
    const radioName = "corvid-choice-" + crypto.getRandomValues(new Uint32Array(4)).join("-");
    const row = group.querySelector(":scope > [data-options]");
    for (const option of options) {
      const label = document.createElement("label");
      label.style.padding = "0.35rem 0.6rem";
      const radio = document.createElement("input");
      radio.type = "radio";
      radio.name = radioName;
      radio.value = option;
      label.append(radio, document.createTextNode(option));
      row.append(label);
    }
  }
  const controls = [...owned('input[name]:not([type=radio]),select[name],textarea[name]'), ...groups];
  const boundName = control => control.dataset.choiceGroup ?? control.name;
  const rowKey = region.parentElement.dataset.rowKeyField;
  const editable = controls.map(boundName);
  if (rowKey && (editable.includes(rowKey) || editable.some(name => !Object.hasOwn(initial, name)) ||
      new Set(editable).size !== editable.length)) throw Error("Invalid editable row field.");
  if (!rowKey && (!names.length || controls.length !== names.length ||
      names.some(name => !controls.some(input => boundName(input) === name)))) {
    throw Error("Each record field needs one matching control.");
  }
  const preview = region.querySelector(":scope > [data-local-preview]");
  const placeholder = /\{([^{}]+)\}/g;
  function fieldName(name) {
    if (!Object.hasOwn(properties, name)) throw Error("Unknown record field: " + name);
    return name;
  }
  const texts = owned("[data-record-text]").map(node => {
    const pattern = node.dataset.recordText;
    for (const match of pattern.matchAll(placeholder)) fieldName(match[1]);
    return {node, pattern};
  });
  const samples = owned("[data-record-swatch]").map(node => {
    const channels = [node.dataset.red, node.dataset.green, node.dataset.blue].map(fieldName);
    if (channels.some(name => properties[name].type !== "integer")) {
      throw Error("A color swatch needs three integer fields.");
    }
    return {node, channels};
  });
  const conditions = owned("[data-choice-field], [data-boolean-field]").map(node => {
    if (node.hasAttribute("data-boolean-field")) {
      const field = fieldName(node.dataset.booleanField);
      if (properties[field].type !== "boolean") throw Error("Expected a boolean field: " + field);
      return {node, field, expected: true};
    }
    const field = fieldName(node.dataset.choiceField);
    const variant = node.dataset.choiceVariant;
    if (!properties[field].enum?.includes(variant) || fieldIsOptional(properties[field])) {
      throw Error("Invalid choice condition for " + field);
    }
    return {node, field, expected: variant};
  });
  const projectionModel = typeof registerProjectionModel === "function"
    ? registerProjectionModel(region, properties) : null;
  let state;
  function select(values) {
    if (!values || Array.isArray(values) || typeof values !== "object" ||
        Object.keys(values).length !== names.length) throw Error("Expected all record fields.");
    const next = Object.create(null);
    for (const name of names) {
      const value = values[name];
      if (!Object.hasOwn(values, name) || !fieldAdmits(properties[name], value)) {
        // The sentence a posted form says for this field, when the page
        // was handed one.
        throw Error(refusals[name] ?? "Invalid " + name + ".");
      }
      next[name] = value;
    }
    state = Object.freeze(next);
    projectionModel?.update(state);
    for (const {node, field, expected} of conditions) node.hidden = state[field] !== expected;
    for (const control of controls) {
      const value = state[boundName(control)];
      if (control.hasAttribute("data-choice-group")) {
        for (const radio of control.querySelectorAll('input[type=radio]')) radio.checked = radio.value === value;
      } else if (control.type === "checkbox") control.checked = value;
      else if (control.value !== (value === null ? "" : String(value))) control.value = value ?? "";
    }
    region.querySelector(":scope > [role=alert]").textContent = "";
    for (const {node, pattern} of texts) {
      const text = pattern.replace(placeholder, (_, name) => state[name] ?? "");
      if (node.textContent !== text) node.textContent = text;
    }
    for (const {node, channels} of samples) {
      node.style.backgroundColor = "rgb(" + channels.map(name => state[name]).join(",") + ")";
    }
    return preview.textContent.trim();
  }
  for (const control of controls) {
    if (control.hasAttribute("data-choice-group")) continue;
    const spec = properties[control.name];
    const expected = fieldControl(spec).type;
    if (control.type !== expected) throw Error("Incorrect control for " + control.name);
    if (control.type === "range" || control.type === "number") {
      control.min = spec.minimum;
      control.max = spec.maximum;
    }
  }
  select(initial);
  for (const control of controls) {
    control.disabled = false;
    control.addEventListener("input", event => {
      const value = control.hasAttribute("data-choice-group") ? event.target.value :
        controlValue(control, properties[control.name]);
      try { select({...state, [boundName(control)]: value}); }
      catch (error) { region.querySelector(":scope > [role=alert]").textContent = error.message; }
    });
  }
  const owner = region.parentElement;
  if (owner.hasAttribute("data-corvid-selection-owner") && document.modelContext?.registerTool) {
    const objectSchema = () => ({type: "object", properties: Object.create(null),
      required: [], additionalProperties: false});
    const inputSchema = objectSchema();
    for (const name of names) {
      const parts = name.split(".");
      let parent = inputSchema;
      for (const [index, part] of parts.entries()) {
        if (!Object.hasOwn(parent.properties, part)) {
          parent.required.push(part);
          parent.properties[part] = index === parts.length - 1 ? properties[name] : objectSchema();
        }
        parent = parent.properties[part];
      }
    }
    function readObject(schema, value, prefix, fields) {
      if (!value || typeof value !== "object" || Array.isArray(value) ||
          Object.keys(value).length !== schema.required.length) throw Error("Expected all record fields.");
      for (const part of schema.required) {
        if (!Object.hasOwn(value, part)) throw Error("Missing " + prefix + part);
        const path = prefix + part;
        const child = schema.properties[part];
        if (child.type === "object") readObject(child, value[part], path + ".", fields);
        else fields[path] = value[part];
      }
    }
    Promise.resolve().then(() => document.modelContext.registerTool({
      name: owner.dataset.corvidTool, description: owner.dataset.corvidDescription,
      inputSchema,
      execute(values) {
        if (!region.isConnected || controls.some(input => input.matches(":disabled"))) {
          throw Error("Selection is unavailable.");
        }
        const fields = Object.create(null);
        readObject(inputSchema, values, "", fields);
        return select(fields);
      },
    })).catch(error => { region.querySelector(":scope > [role=alert]").textContent = error.message; });
  }
}
