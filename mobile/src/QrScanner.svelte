<script lang="ts">
  import { onMount } from "svelte";
  import { fade } from "svelte/transition";
  import jsQR from "jsqr";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import type { MobileClient } from "./client.svelte";

  // Reads the pairing QR code with the camera of the browser. The Android app has its own reader.
  let { client }: { client: MobileClient } = $props();

  let video = $state<HTMLVideoElement>();
  let problem = $state("");
  /** The QR code in view is not one of Lume's. */
  let unknown = $state(false);

  function failure(error: unknown) {
    const name = (error as Error)?.name;
    if (name === "NotAllowedError") {
      return client.tr("Lume has no access to the camera. Allow it in the iPhone's Settings, under Safari → Camera, and try again.", "O Lume está sem acesso à câmera. Libere nos Ajustes do iPhone, em Safari → Câmera, e tente de novo.");
    }
    if (name === "NotFoundError") return client.tr("No camera was found.", "Nenhuma câmera foi encontrada.");
    return client.tr("Could not open the camera. Close other apps that use it and try again.", "Não foi possível abrir a câmera. Feche outros apps que a usam e tente de novo.");
  }

  onMount(() => {
    let stream: MediaStream | null = null;
    let timer: ReturnType<typeof setTimeout> | undefined;
    let closed = false;
    const canvas = document.createElement("canvas");
    const context = canvas.getContext("2d", { willReadFrequently: true });

    function look() {
      if (closed || !video || !context) return;
      const size = Math.min(video.videoWidth, video.videoHeight);
      if (size) {
        // The middle of the picture, which is what the frame on the screen shows.
        const side = Math.min(size, 640);
        canvas.width = canvas.height = side;
        context.drawImage(video, (video.videoWidth - size) / 2, (video.videoHeight - size) / 2, size, size, 0, 0, side, side);
        const found = jsQR(context.getImageData(0, 0, side, side).data, side, side, { inversionAttempts: "dontInvert" });
        if (found?.data) {
          if (client.finishScan(found.data)) return;
          unknown = true;
        }
      }
      timer = setTimeout(look, 140);
    }

    void (async () => {
      try {
        const opened = await navigator.mediaDevices.getUserMedia({ audio: false, video: { facingMode: { ideal: "environment" }, width: { ideal: 1280 }, height: { ideal: 1280 } } });
        if (closed) { for (const track of opened.getTracks()) track.stop(); return; }
        stream = opened;
        video!.srcObject = opened;
        await video!.play();
        look();
      } catch (error) {
        if (!closed) problem = failure(error);
      }
    })();

    return () => {
      closed = true;
      clearTimeout(timer);
      for (const track of stream?.getTracks() ?? []) track.stop();
    };
  });
</script>

<div class="scanner" role="dialog" aria-modal="true" aria-label={client.tr("Scan QR code", "Escanear QR Code")} in:fade={{ duration: 160 }}>
  <!-- svelte-ignore a11y_media_has_caption -->
  <video bind:this={video} playsinline muted></video>
  <button class="close" type="button" aria-label={client.tr("Close", "Fechar")} onclick={() => client.closeScanner()}><LumeIcon name="close" size={18} /></button>
  {#if problem}
    <div class="problem" role="alert">
      <LumeIcon name="warning" size={20} />
      <p>{problem}</p>
      <button type="button" onclick={() => client.closeScanner()}>{client.tr("Back", "Voltar")}</button>
    </div>
  {:else}
    <div class="frame" aria-hidden="true"></div>
    <p class="hint" aria-live="polite">
      {unknown
        ? client.tr("This is not a Lume pairing QR code.", "Este não é um QR de pareamento do Lume.")
        : client.tr("Point at the QR code in Lume → Settings → Mobile access", "Aponte para o QR em Lume → Ajustes → Acesso mobile")}
    </p>
  {/if}
</div>

<style>
  .scanner { position: absolute; z-index: 60; inset: 0; display: grid; place-items: center; overflow: hidden; color: #fff; background: #000; }
  video { position: absolute; inset: 0; width: 100%; height: 100%; object-fit: cover; }
  .frame { position: relative; width: min(68vw, 280px); aspect-ratio: 1; border: 3px solid rgba(255, 255, 255, .92); border-radius: 28px; box-shadow: 0 0 0 200vmax rgba(0, 0, 0, .48); }
  .close { position: absolute; z-index: 1; top: calc(var(--safe-top) + 14px); right: 16px; width: 44px; height: 44px; display: grid; place-items: center; border: 0; border-radius: 50%; color: #fff; background: rgba(0, 0, 0, .55); }
  .hint { position: absolute; right: 24px; bottom: calc(var(--safe-bottom) + 40px); left: 24px; margin: 0; font-size: 15px; font-weight: 640; line-height: 1.45; text-align: center; }
  .problem { position: relative; max-width: 330px; padding: 24px; display: grid; justify-items: center; gap: 14px; text-align: center; }
  .problem p { margin: 0; font-size: 15px; line-height: 1.5; }
  .problem button { height: 46px; padding: 0 22px; border: 0; border-radius: 14px; color: #101713; background: #fff; font-size: 15px; font-weight: 720; }
</style>
