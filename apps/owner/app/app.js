// The screens of Runnable Reeve (T-UX-950). This is only the start: how to call the core, and the
// line that shows it works. The shapes are in crates/reeve-app/src/api.rs.

// The key comes behind the "#" of the first address. It is kept for this tab and taken out of the
// address, so it is not in the history and not in a shared link.
const given = new URLSearchParams(location.hash.slice(1)).get("key");
if (given) {
  sessionStorage.setItem("reeve-key", given);
  history.replaceState(null, "", location.pathname);
}

let lang = "en";

async function call(path, body) {
  const answer = await fetch(`/api/v1${path}?lang=${lang}`, {
    method: body === undefined ? "GET" : "POST",
    headers: {
      "X-Reeve-Key": sessionStorage.getItem("reeve-key") || "",
      ...(body === undefined ? {} : { "Content-Type": "application/json" }),
    },
    body: body === undefined ? undefined : JSON.stringify(body),
  });
  return { ok: answer.ok, data: await answer.json() };
}

async function show() {
  const { ok, data } = await call("/status");
  // Every text is data. It is written as text, never as markup.
  document.getElementById("app").textContent = ok
    ? `${data.business_name ?? "Reeve"}: ${data.now.text}`
    : `${data.error.message} ${data.error.next_step}`;
}

show();
