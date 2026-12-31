// Decode the declared item before giving a row function access to it.
// Records use their public JSON keys and choices carry positional fields.
function streamItem(value, type, shapes) {
  if (type === "String") {
    if (typeof value !== "string") throw Error("Expected String");
    return value;
  }
  if (!value || typeof value !== "object" || Array.isArray(value)) throw Error("Expected item");
  const shape = shapes[type];
  if (shape.fields) {
    const record = Object.create(null);
    for (const [name, key, fieldType] of shape.fields) {
      if (!Object.hasOwn(value, key)) throw Error("Missing field");
      record[name] = streamItem(value[key], fieldType, shapes);
    }
    return record;
  }
  if (value.tag !== "variant" || value.type !== type || !Object.hasOwn(shape.cases, value.variant)) {
    throw Error("Unknown choice");
  }
  const fields = shape.cases[value.variant];
  if (!Array.isArray(value.fields) || fields.length !== value.fields.length) throw Error("Invalid payload");
  return {variant: value.variant, fields: fields.map((t, i) => streamItem(value.fields[i], t, shapes))};
}

function renderStreamRow(program, item) {
  function call(name, args) {
    const fn = program.functions[name];
    const locals = new Map(fn.params.map((p, i) => [p, args[i]]));
    return block(fn.body, locals);
  }
  function block(body, locals) {
    for (const [op, a, b, nested] of body) {
      switch (op) {
        case "return": return evaluate(a, locals);
        case "let": locals.set(a, evaluate(b, locals)); break;
        case "expr": evaluate(a, locals); break;
        case "for":
          for (const value of evaluate(b, locals)) block(nested, new Map(locals).set(a, value));
          break;
        default: throw Error("Unknown statement");
      }
    }
  }
  function evaluate([op, a, b], locals) {
    const args = expressions => expressions.map(expr => evaluate(expr, locals));
    switch (op) {
      case "string": return a;
      case "list": return args(a);
      case "read":
        if (!locals.has(a)) throw Error("Unknown binding");
        return locals.get(a);
      case "field": {
        const value = evaluate(a, locals);
        if (!Object.hasOwn(value, b)) throw Error("Missing field");
        return value[b];
      }
      case "concat": {
        const left = evaluate(a, locals), right = evaluate(b, locals);
        if (typeof left !== "string" || typeof right !== "string") throw Error("Expected strings");
        return left + right;
      }
      case "replace": {
        const [from, to] = args(b);
        return evaluate(a, locals).replaceAll(from, () => to);
      }
      case "append": return evaluate(a, locals).push(...args(b));
      case "join": return evaluate(a, locals).join(...args(b));
      case "view": return {html: evaluate(a[0], locals)};
      case "call": return call(a, args(b));
      case "match": {
        const value = evaluate(a, locals);
        const branch = b.find(([variant]) => variant === value.variant);
        if (!branch) throw Error("Missing choice arm");
        const scope = new Map(locals);
        branch[1].forEach((name, i) => scope.set(name, value.fields[i]));
        return evaluate(branch[2], scope);
      }
      default: throw Error("Unknown row expression");
    }
  }
  return call(program.entry, [item]).html;
}
