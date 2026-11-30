import { commands } from "../bindings";

const AAC = 'audio/mp4; codecs="mp4a.40.2"';
const BASIC: MediaKeySystemConfiguration[] = [{ audioCapabilities: [{ contentType: AAC }] }];
const MUSICKIT: MediaKeySystemConfiguration[] = [
  {
    initDataTypes: ["keyids", "cenc"],
    distinctiveIdentifier: "optional",
    persistentState: "required",
    audioCapabilities: [{ contentType: AAC, robustness: "SW_SECURE_CRYPTO" }],
  },
];

async function supports(keySystem: string, config: MediaKeySystemConfiguration[]) {
  try {
    await navigator.requestMediaKeySystemAccess(keySystem, config);
    return true;
  } catch {
    return false;
  }
}

async function boot() {
  const [widevine, playready, musickit_drm] = await Promise.all([
    supports("com.widevine.alpha", BASIC),
    supports("com.microsoft.playready.recommendation", BASIC),
    supports("com.widevine.alpha", MUSICKIT),
  ]);
  await commands.playerReport({ Booted: { secure_context: isSecureContext, widevine, playready, musickit_drm } });
  await commands.playerToken().catch(() => null);
}

boot();
