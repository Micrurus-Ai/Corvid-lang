// The driver's graph is an ordered tree per entry or route. Keep each
// branch path separate, including paths the compiler says have no steps.
function agentGraphView(graph) {
  const view = h("section", {class: "card graph-tree", "aria-labelledby": "graph-title"},
    h("h2", {id: "graph-title"}, "Agent graph"));
  if (graph.schema !== "corvid.agent_graph.v1") {
    view.append(h("p", {}, "Unsupported agent graph schema: " + graph.schema));
    return view;
  }

  function locationText(location) {
    return (location.file || graph.file) + ":" + location.line + ":" + location.column;
  }

  function node(item, label) {
    const row = h("li", {id: "graph-" + item.id, "data-graph-id": item.id},
      h("strong", {}, label), " ", h("span", {class: "muted"}, locationText(item.location)));
    if (item.dangerous) row.append(" (dangerous)");
    if (item.guards) row.append(" — guards " + item.guards);
    if (item.steps?.length) row.append(steps(item.steps));
    if (item.paths?.length) {
      const paths = h("ol", {});
      item.paths.forEach((path, index) => {
        paths.append(h("li", {"data-graph-path": index + 1}, "Path " + (index + 1),
          path.length ? steps(path) : " — no steps"));
      });
      row.append(paths);
    }
    return row;
  }

  function steps(items) {
    const list = h("ol", {});
    for (const step of items) {
      const kind = step.kind.replaceAll("_", " ");
      list.append(node(step, step.name ? kind + " " + step.name : kind));
    }
    return list;
  }

  const roots = h("ul", {});
  for (const entry of graph.entries) {
    const row = node(entry, entry.kind + " " + entry.name);
    for (const use of entry.action?.used_by || []) {
      row.append(h("div", {}, use.builder + " in " + use.in + " at " + locationText(use.location)));
    }
    roots.append(row);
  }
  for (const route of graph.routes || []) {
    roots.append(node(route, route.live ? "live " + route.path + " → " + route.live :
      route.method + " " + route.path));
  }
  for (const schedule of graph.schedules || []) {
    const row = node(schedule, "schedule " + schedule.cron + " " + schedule.zone);
    row.append(" → ", h("a", {href: "#graph-" + encodeURIComponent(schedule.runs)}, schedule.runs));
    roots.append(row);
  }
  view.append(roots.childElementCount ? roots : h("p", {}, "No graph entry points."));
  if (graph.never_reached.length) {
    const list = h("ul", {});
    for (const item of graph.never_reached) {
      list.append(h("li", {}, item.kind + " " + item.name + " " + locationText(item.location)));
    }
    view.append(h("h3", {}, "Never reached"), list);
  }
  return view;
}
