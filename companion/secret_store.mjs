// Uzun ömürlü giriş anahtarlarını Windows DPAPI ile yalnız bu Windows
// kullanıcısının çözebileceği biçimde saklar. Değer süreç argümanında değil,
// ortam değişkeninde PowerShell'e aktarılır.
import { execFile } from "node:child_process";
import { promisify } from "node:util";

const execFileAsync = promisify(execFile);
const DPAPI_PREFIX = "dpapi:";
const PLAIN_PREFIX = "plain:";

const PROTECT_SCRIPT = "Add-Type -AssemblyName System.Security; $b=[Convert]::FromBase64String($env:TRACER_SECRET_IN); [Convert]::ToBase64String([System.Security.Cryptography.ProtectedData]::Protect($b,$null,'CurrentUser'))";
const UNPROTECT_SCRIPT = "Add-Type -AssemblyName System.Security; $b=[Convert]::FromBase64String($env:TRACER_SECRET_IN); [Convert]::ToBase64String([System.Security.Cryptography.ProtectedData]::Unprotect($b,$null,'CurrentUser'))";

async function runDpapi(script, inputBase64) {
  const { stdout } = await execFileAsync("powershell.exe", ["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-Command", script], {
    windowsHide: true,
    timeout: 15_000,
    env: { ...process.env, TRACER_SECRET_IN: inputBase64 },
  });
  return String(stdout).trim();
}

export async function protectSecret(plainText, { platform = process.platform } = {}) {
  const value = String(plainText || "");
  if (!value) return "";
  const input = Buffer.from(value, "utf8").toString("base64");
  // DPAPI yalnız Windows'ta vardır; geliştirme ortamında açıkça işaretlenir.
  if (platform !== "win32") return `${PLAIN_PREFIX}${input}`;
  return `${DPAPI_PREFIX}${await runDpapi(PROTECT_SCRIPT, input)}`;
}

export async function unprotectSecret(stored, { platform = process.platform } = {}) {
  const value = String(stored || "");
  if (!value) return "";
  if (value.startsWith(PLAIN_PREFIX)) return Buffer.from(value.slice(PLAIN_PREFIX.length), "base64").toString("utf8");
  if (!value.startsWith(DPAPI_PREFIX)) throw new Error("Saklanan anahtar biçimi tanınmadı.");
  if (platform !== "win32") throw new Error("Bu anahtar yalnız kaydedildiği Windows hesabında çözülebilir.");
  const output = await runDpapi(UNPROTECT_SCRIPT, value.slice(DPAPI_PREFIX.length));
  return Buffer.from(output, "base64").toString("utf8");
}
