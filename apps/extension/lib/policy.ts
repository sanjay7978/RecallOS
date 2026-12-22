const sensitiveWords = new Set(
  "account accounts admin auth authorize billing callback checkout credentials dashboard inbox internal local localhost login logout mail oauth oauth2 password private profile register reset secret session settings signin signup sso token tokens vpn webmail".split(" "),
);
const nonPublicSuffixes = new Set("arpa corp example home internal invalid lan local localhost onion test".split(" "));
const tokenPrefixes = ["ghp_", "gho_", "github_pat_", "xoxb-", "xoxp-", "sk-", "akia", "eyj"];
const tokenLike = (value: string) => tokenPrefixes.some(prefix => value.toLowerCase().startsWith(prefix));

export function validHost(host: string): boolean {
  const labels = host.split(".");
  const suffix = labels.at(-1) ?? "";
  return host.length <= 253 && labels.length > 1 && /^[a-z]{2,24}$/.test(suffix)
    && !nonPublicSuffixes.has(suffix)
    && labels.every(label => /^[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?$/.test(label)
      && !label.startsWith("xn--") && !label.split("-").some(word => sensitiveWords.has(word)));
}

function safePath(path: string): boolean {
  if (path === "/") return true;
  const segments = path.slice(1).replace(/\/$/, "").split("/");
  return segments.length <= 12 && segments.every(segment =>
    /^[A-Za-z0-9_.-]{1,48}$/.test(segment) && !segment.startsWith(".")
    && !/^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(segment)
    && !tokenLike(segment)
    && !segment.split(/[-_.]/).some(word =>
      !word || word.length >= 24 || sensitiveWords.has(word.toLowerCase())
      || tokenLike(word) || /^[0-9a-f]{12,}$/i.test(word)
    )
  );
}

export function sanitizeUrl(raw: string | undefined, allowed: ReadonlySet<string>): string | undefined {
  if (!raw || raw.length > 8192) return;
  const base = raw.split(/[?#]/, 1)[0] ?? "";
  if (/[\x00-\x20\x7f\\]/.test(base)) return;
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return;
  }
  const canonical = parsed.origin + parsed.pathname;
  if (parsed.protocol !== "https:" || parsed.username || parsed.password || parsed.port
    || !allowed.has(parsed.hostname) || !validHost(parsed.hostname) || !safePath(parsed.pathname)
    || canonical !== base || canonical.length > 1024) return;
  return canonical;
}

export function sanitizeTitle(title: string | undefined): string | undefined {
  const trimmed = title?.trim();
  if (!trimmed || new TextEncoder().encode(trimmed).length > 512
    || /[<>@\p{Cc}\u200b-\u200f\u202a-\u202e\u2060-\u2069\ufeff]/u.test(trimmed)
    || /bearer |authorization:|password|access token|api key|api_key|private key|:\/\//i.test(trimmed)
    || trimmed.split(/\s+/).some(word => tokenLike(word.replace(/^[^A-Za-z0-9]+|[^A-Za-z0-9]+$/g, "")))) return;
  return trimmed;
}

export function canExport(incognitoContext: unknown, incognitoWindow: unknown): boolean {
  return incognitoContext === false && incognitoWindow === false;
}
