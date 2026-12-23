export async function api(method, path, body) {
  const res = await fetch(`/api${path}`, {
    method,
    headers: body === undefined ? {} : { "Content-Type": "application/json" },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  const data = await res.json().catch(() => ({}));
  if (!res.ok) {
    const e = new Error(data.error || `Error ${res.status}`);
    e.status = res.status;
    e.data = data;
    throw e;
  }
  return data;
}

export const when = (s) => (s ? new Date(s * 1000).toLocaleString() : "never");

/** Groups as a flat list in tree order, with depth and full path. */
export function tree(groups) {
  const out = [];
  const ids = new Set(groups.map((g) => g.id));
  const walk = (parent, depth, path) => {
    for (const g of groups.filter((x) => (ids.has(x.parent) ? x.parent : null) === parent)) {
      const p = path ? `${path} › ${g.name}` : g.name;
      out.push({ ...g, depth, path: p });
      walk(g.id, depth + 1, p);
    }
  };
  walk(null, 0, "");
  return out;
}

export function subtree(groups, id) {
  const set = new Set([id]);
  for (const g of tree(groups)) if (set.has(g.parent)) set.add(g.id);
  return set;
}
