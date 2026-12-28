// Luật chặn của Zalo (đường dẫn đối chiếu với thư viện zca-js)
const ZALO = {
  seen: /\/api\/(message|group)\/(seenv2|deliveredv2)(\?|$)/,
  typing: /\/api\/(message|group)\/typing(\?|$)/,
  online: /\/api\/social\/profile\/ping(\?|$)/
};
function zaloBlockKind(url, p) {
  let u;
  try { u = new URL(url); } catch { return null; }
  if (!/(^|\.)(zalo\.me|zaloapp\.com)$/.test(u.hostname)) return null;
  for (const k of Object.keys(ZALO)) if (p[k] && ZALO[k].test(u.pathname)) return k;
  return null;
}
module.exports = { zaloBlockKind };
