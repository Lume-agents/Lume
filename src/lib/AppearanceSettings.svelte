<script lang="ts">
  import type { Snippet } from "svelte";
  import { cubicOut } from "svelte/easing";
  import { fly } from "svelte/transition";
  import AccentColorPicker from "$lib/AccentColorPicker.svelte";
  import EffortMascot from "$lib/EffortMascot.svelte";
  import { normalizeMascot, type EffortTier, type MascotVariant } from "$lib/effortMood";
  import type { Backdrop, LiveWallpaper, PanelStyle, Preferences, SurfacePalette } from "$lib/domain";
  import type { AppearanceTab } from "$lib/appearanceTabs";
  import type { Language } from "$lib/i18n";
  import LookPreview, { type WallpaperKit } from "$lib/LookPreview.svelte";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingsIcon, { type SettingsIconName } from "$lib/SettingsIcon.svelte";
  import SettingSlider from "$lib/SettingSlider.svelte";
  import {
    accentChoices, appearanceAttributes, appearanceBaseCss, appearanceThemes, backdropBackground, backdropColorIn, backdropColors, backdropPresets, backdropStyles, clearestPanel,
    darkBases, lightBases, normalizeBackdrop, normalizePanelOpacity, normalizePanelStyle, paintedBackdrop, panelStyles, workspaceCanvas,
  } from "$lib/appearance";
  import { activeLook, appearanceLooks, keepOwnLook, lookPatch, ownLook, plainLook, sameLook, savedLooks, saveLooks, type AppearanceLook, type OwnLook } from "$lib/appearanceLooks";

  let { preferences, language, dark, onpatch, typography, backdropImage, image, phone = false, preview = true, wallpapers, tab = $bindable("looks") }: {
    preferences: Preferences;
    language: Language;
    /** The color mode in effect now (a "system" choice already resolved). */
    dark: boolean;
    /** Saves a change; calls are queued, so a slider can commit freely. */
    onpatch: (patch: Partial<Preferences>) => unknown;
    /** The Text section, when the window offers fonts. */
    typography?: Snippet;
    /** Options of the user's own background picture, where the window has one. */
    backdropImage?: Snippet;
    image?: { url: string; shown: boolean; show: () => void; hide: () => void };
    /** For the phone's own look: bigger text and upright pictures, without the options only a window has. */
    phone?: boolean;
    /** A small window with the look in use, for the places that cannot see the Workspace behind the settings. */
    preview?: boolean;
    wallpapers?: WallpaperKit;
    tab?: AppearanceTab;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  let chain: Promise<unknown> = Promise.resolve();
  function patch(next: Partial<Preferences>) { chain = chain.then(() => onpatch(next)).catch(() => undefined); }

  const attributes = $derived(appearanceAttributes(preferences));
  const theme = $derived(appearanceThemes.find((item) => item.value === attributes.theme) ?? appearanceThemes[0]);
  const accent = $derived(attributes.accent ?? theme.accent);
  const accentShown = $derived((dark ? attributes.accentCss : attributes.accentStrongCss) ?? accent);
  const mode = $derived<"system" | "light" | "dark">(preferences.darkMode === undefined || preferences.darkMode === null ? "system" : preferences.darkMode ? "dark" : "light");
  const baseValue = $derived(dark ? preferences.darkBase : preferences.lightBase);
  const palette = $derived<SurfacePalette>((dark ? preferences.customDarkSurfaces : preferences.customLightSurfaces) ?? {});
  const canvas = $derived(workspaceCanvas(preferences, dark));
  const savedBackdrop = $derived(normalizeBackdrop(preferences.backdrop));
  // Sliders show their value while dragged and save when released.
  let live = $state<Partial<Backdrop>>({});
  let liveOpacity = $state<number | null>(null);
  const shown = $derived<Preferences>({ ...preferences, backdrop: { ...savedBackdrop, ...live }, panelOpacity: liveOpacity ?? preferences.panelOpacity });
  const backdrop = $derived(paintedBackdrop(shown, dark));
  const chosen = $derived({ ...savedBackdrop, ...live });
  const gradient = $derived(backdrop.style !== "solid");
  /** The colors picked read badly in this mode, so it shows them lighter or darker. */
  const adapted = $derived(gradient && [chosen.from, chosen.to].some((color) => color && backdropColorIn(color, dark) !== color));
  const pictured = $derived(chosen.live.scene !== "none" || Boolean(image?.shown && image.url));

  function setBackdrop(change: Partial<Backdrop>) {
    live = {};
    patch({ backdrop: { ...savedBackdrop, ...change } });
  }
  /** Until it is saved, a change only shows here: the slider is still being dragged. */
  function setLive(change: Partial<LiveWallpaper>, save = true) {
    const next = { live: { ...savedBackdrop.live, ...change } };
    if (save) setBackdrop(next); else live = { ...live, ...next };
  }

  const tabs = $derived<Array<{ id: AppearanceTab; icon: SettingsIconName; label: string }>>([
    { id: "looks", icon: "looks", label: tr("Look", "Visual") },
    { id: "scene", icon: "scene", label: tr("Scene", "Cenário") },
    { id: "colors", icon: "colors", label: tr("Colors", "Cores") },
    ...(!phone ? [{ id: "panels" as const, icon: "panels" as const, label: tr("Panels", "Painéis") }] : []),
    ...(typography ? [{ id: "type" as const, icon: "type" as const, label: tr("Text", "Texto") }] : []),
    { id: "mascot", icon: "mascot", label: tr("Mascot", "Mascote") },
  ]);
  const active = $derived(tabs.some(({ id }) => id === tab) ? tab : "looks");
  /** The other sections show the look in their own cards. */
  const previewed = $derived(preview && (active === "scene" || active === "colors"));
  function onTabKey(event: KeyboardEvent) {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0;
    if (!step) return;
    event.preventDefault();
    tab = tabs[(tabs.findIndex(({ id }) => id === active) + step + tabs.length) % tabs.length].id;
    const row = event.currentTarget as HTMLElement;
    requestAnimationFrame(() => row.querySelector<HTMLElement>("[aria-selected=true]")?.focus());
  }

  // Looks. Choosing one keeps the user's own mix, so nothing they put together is lost.
  const modes = $derived<Array<{ id: typeof mode; icon: SettingsIconName; label: string }>>([
    { id: "light", icon: "sun", label: tr("Light", "Claro") },
    { id: "dark", icon: "moon", label: tr("Dark", "Escuro") },
    { id: "system", icon: "auto", label: tr("Automatic", "Automático") },
  ]);
  const frame = $derived(phone ? "phone" as const : "window" as const);
  const grid = $derived(phone ? { cols: 90, rows: 160 } : { cols: 190, rows: 107 });
  const current = $derived(activeLook(preferences));
  let kept = $state<OwnLook[]>(savedLooks());
  const mine = $derived(ownLook(preferences));
  const own = $derived(current || kept.some((look) => sameLook(look, mine)) ? kept : [mine, ...kept]);
  const looks = $derived([...appearanceLooks, plainLook]);
  let pointed = $state("");
  // The pictures are drawn one after the other, so opening this page stays smooth.
  let ready = $state(0);
  $effect(() => {
    if (active !== "looks") { ready = 0; return; }
    const timer = setInterval(() => { ready += 1; if (ready > 16) clearInterval(timer); }, 40);
    return () => clearInterval(timer);
  });
  const keep = () => { kept = keepOwnLook(preferences, kept); };
  const chooseLook = (look: AppearanceLook) => { keep(); patch(lookPatch(look, preferences)); };
  const chooseOwn = (look: OwnLook) => { keep(); patch($state.snapshot(look) as OwnLook); };
  const dropOwn = (look: OwnLook) => { kept = saveLooks(kept.filter((other) => !sameLook(other, look))); };

  // Colors.
  type Surface = { id: string; label: string; theme: string; css: string; on: boolean; change: Partial<Preferences> };
  const surfaces = $derived.by<Surface[]>(() => {
    const key = dark ? "darkBase" : "lightBase";
    // A chosen surface shows at once: a color picked earlier for the Workspace would otherwise hide it.
    const clear: Partial<Preferences> = dark ? { workspaceDarkBackgroundColor: undefined, workspaceBackgroundColor: undefined } : { workspaceLightBackgroundColor: undefined };
    const bases = (dark ? darkBases : lightBases).map((base): Surface => ({
      id: base.value, label: tr(base.label, base.labelPt), theme: attributes.theme, css: appearanceBaseCss({ ...preferences, [key]: base.value }), on: baseValue === base.value, change: { ...clear, [key]: base.value },
    }));
    const tints = appearanceThemes.map((item): Surface => ({
      id: item.value, label: item.label, theme: item.value, css: "", on: baseValue === "theme" && attributes.theme === item.value, change: { ...clear, [key]: "theme", appearanceTheme: item.value },
    }));
    return [bases[0], ...tints, ...bases.filter(({ id }) => id !== "theme" && id !== "backdrop")];
  });
  function setPalette(key: keyof SurfacePalette, color: string | undefined) {
    const next = { ...palette, [key]: color };
    patch(dark ? { customDarkSurfaces: next, darkBase: "custom" } : { customLightSurfaces: next, lightBase: "custom" });
  }
  const surfaceReady = $derived(dark
    ? ["#000000", "#0a0b0c", "#101214", "#16181b", "#1c1f24", "#14231c", "#101f28", "#1b1726"]
    : ["#ffffff", "#f6f7f8", "#eceef0", "#e3e5e8", "#f3efe6", "#e9eee8", "#e5edf0", "#ece9f1"]);
  const surfaceFields = $derived<Array<{ key: keyof SurfacePalette; label: string; hint: string }>>([
    { key: "canvas", label: phone ? tr("Screen", "Tela") : tr("Window", "Janela"), hint: tr("Behind everything", "Atrás de tudo") },
    { key: "surface", label: tr("Panels", "Painéis"), hint: tr("Chats, cards and menus", "Chats, cartões e menus") },
    { key: "sidebar", label: phone ? tr("Bars", "Barras") : tr("Sidebar", "Barra lateral"), hint: phone ? tr("At the top and the bottom", "Em cima e embaixo") : tr("Side panels", "Painéis laterais") },
  ]);
  const surfaceFallback = $derived((key: keyof SurfacePalette) => {
    const base = (dark ? darkBases : lightBases).find((item) => item.value === (dark ? "graphite" : "white"))?.pigments;
    return (key === "canvas" ? base?.canvas : key === "surface" ? base?.surface : base?.sidebar) ?? (dark ? "#14231c" : "#e9eee8");
  });
  const ownCanvas = $derived((dark ? preferences.workspaceDarkBackgroundColor ?? preferences.workspaceBackgroundColor : preferences.workspaceLightBackgroundColor) ?? undefined);

  // The scene section.
  const gradientOf = (colors: Partial<Backdrop>) => backdropBackground(paintedBackdrop({ ...shown, backdrop: { ...chosen, ...colors } }, dark)) || canvas.color;
  const effects = $derived(([
    { key: "glow", label: tr("Glow", "Brilho"), hint: tr("A soft accent light from the top", "Uma luz suave do destaque, vinda de cima") },
    { key: "grain", label: tr("Grain", "Granulado"), hint: tr("Fine film grain", "Granulado fino de filme") },
    { key: "vignette", label: tr("Vignette", "Vinheta"), hint: tr("Darkens the edges", "Escurece as bordas") },
  ] as Array<{ key: "glow" | "grain" | "vignette"; label: string; hint: string }>).filter(({ key }) => !phone || key !== "grain"));
  const panelStyle = $derived<PanelStyle>(normalizePanelStyle(preferences.panelStyle));

  // The mascot cards act out every effort in turn, so the choice is seen moving.
  const mascot = $derived(normalizeMascot(preferences.mascot));
  const mascots = $derived<Array<{ id: MascotVariant; label: string; hint: string }>>([
    { id: "new", label: tr("New", "Novo"), hint: tr("The smarter Lume of 1.0", "O Lume mais esperto da 1.0") },
    { id: "classic", label: tr("Classic", "Clássico"), hint: tr("The beloved original pixel dino", "O querido dino de pixel original") },
  ]);
  let previewTier = $state<EffortTier>(0);
  $effect(() => {
    if (active !== "mascot") return;
    previewTier = 0;
    const timer = setInterval(() => (previewTier = ((previewTier + 1) % 7) as EffortTier), 1500);
    return () => clearInterval(timer);
  });
  const still = () => typeof matchMedia === "function" && matchMedia("(prefers-reduced-motion: reduce)").matches;
</script>

{#snippet lookCard(id: string, label: string, on: boolean, look: Partial<Preferences>, index: number, choose: () => void)}
  {@const own = { ...preferences, ...look }}
  <button class="ap-look" class:on type="button" aria-pressed={on} onpointerenter={() => (pointed = id)} onpointerleave={() => (pointed = "")} onclick={choose}>
    <span class="ap-picture">{#if index < ready}<LookPreview preferences={own} {dark} {wallpapers} {frame} {grid} moving={on || pointed === id} image={own.backdrop.live.scene === "none" && image?.shown && look.backdrop === undefined ? image.url : ""} />{/if}</span>
    <span class="ap-name">{label}{#if on}<i class="ap-check"><LumeIcon name="check" size={11} /></i>{/if}</span>
  </button>
{/snippet}

<div class="appearance" class:dark class:phone style={attributes.baseCss} data-appearance={attributes.theme} style:--ap-accent={accentShown}>
  <div class="ap-top">
    <div class="ap-tabs" role="tablist" tabindex="-1" aria-label={tr("Appearance sections", "Seções da aparência")} onkeydown={onTabKey}>
      {#each tabs as item (item.id)}
        <button class:on={active === item.id} type="button" role="tab" aria-selected={active === item.id} tabindex={active === item.id ? 0 : -1} onclick={() => (tab = item.id)}><SettingsIcon name={item.icon} size={20} />{item.label}</button>
      {/each}
    </div>
    {#if previewed}<div class="ap-preview"><LookPreview preferences={shown} {dark} {wallpapers} frame={active === "scene" && (gradient || pictured) ? "none" : frame} top strength={backdrop.live.strength} image={image?.shown && backdrop.live.scene === "none" ? image.url : ""} moving grid={{ cols: 230, rows: 66 }} /></div>{/if}
  </div>

  {#key active}
    <div class="ap-page" in:fly={{ y: still() ? 0 : 8, duration: still() ? 0 : 200, easing: cubicOut }}>
      {#if active === "looks"}
        <section class="ap-section">
          <h3>{tr("Mode", "Modo")}</h3>
          <div class="ap-modes" role="radiogroup" aria-label={tr("Color mode", "Modo de cores")}>
            {#each modes as item (item.id)}
              <button class:on={mode === item.id} type="button" role="radio" aria-checked={mode === item.id} onclick={() => patch({ darkMode: item.id === "system" ? undefined : item.id === "dark" })}>
                <span class="ap-picture">
                  <LookPreview {preferences} dark={item.id !== "light"} {wallpapers} {frame} {grid} />
                  {#if item.id === "system"}<span class="ap-day"><LookPreview {preferences} dark={false} {wallpapers} {frame} {grid} /></span>{/if}
                </span>
                <span class="ap-name"><SettingsIcon name={item.icon} size={14} />{item.label}</span>
              </button>
            {/each}
          </div>
        </section>
        <section class="ap-section">
          <h3>{tr("Looks", "Visuais")}<small>{phone ? tr("Scene and colors that go together", "Cenário e cores que combinam") : tr("Scene, colors and panels that go together", "Cenário, cores e painéis que combinam")}</small></h3>
          <div class="ap-looks">
            {#each own as look, index (JSON.stringify(look))}
              {@const on = sameLook(look, mine)}
              <div class="ap-own">
                {@render lookCard(`own-${index}`, `${tr("Your look", "Seu visual")}${own.length > 1 ? ` ${own.length - index}` : ""}`, on, on ? {} : look, index, () => { if (!on) chooseOwn(look); })}
                {#if !on}<button class="ap-drop" type="button" aria-label={tr("Forget this look", "Esquecer este visual")} title={tr("Forget this look", "Esquecer este visual")} onclick={() => dropOwn(look)}><LumeIcon name="close" size={11} /></button>{/if}
              </div>
            {/each}
            {#each looks as look, index (look.id)}
              {@render lookCard(look.id, tr(look.label, look.labelPt), current?.id === look.id, lookPatch(look, preferences), index + own.length, () => chooseLook(look))}
            {/each}
          </div>
          {#if own.length}<p class="ap-hint">{tr("What you put together yourself stays here when you try another look.", "O que você montou continua guardado aqui quando você testa outro visual.")}</p>{/if}
        </section>
      {:else if active === "scene"}
        {#if wallpapers}
          {@const Scenes = wallpapers.Scenes}
          <section class="ap-section">
            <h3>{tr("Scene", "Cenário")}<small>{tr("Drawn in dots, in your colors", "Desenhado em pontos, nas suas cores")}</small></h3>
            <Scenes settings={backdrop.live} {language} {mascot} {image} look={`${dark} ${attributes.theme} ${accent} ${attributes.baseCss}`} backdrop={backdropColors(backdrop, canvas.color, accent)} background={backdropBackground(backdrop) || canvas.color} onchange={setLive} />
          </section>
        {/if}
        {#if backdropImage && image?.shown && image.url && backdrop.live.scene === "none"}<section class="ap-section"><div class="ap-card ap-host">{@render backdropImage()}</div></section>{/if}
        <section class="ap-section">
          <h3>{tr("Background color", "Cor do fundo")}</h3>
          <div class="ap-styles" role="group" aria-label={tr("Background style", "Estilo do fundo")}>
            {#each backdropStyles as option (option.value)}
              <button class:on={backdrop.style === option.value} type="button" aria-pressed={backdrop.style === option.value} onclick={() => setBackdrop({ style: option.value })}>
                <i style:background={gradientOf({ style: option.value })}></i>{tr(option.label, option.labelPt)}
              </button>
            {/each}
          </div>
          {#if gradient}
            <div class="ap-gradients">
              {#each backdropPresets as preset (preset.id)}
                <button type="button" title={tr(preset.label, preset.labelPt)} aria-label={tr(preset.label, preset.labelPt)} class:on={chosen.from === preset.from && chosen.to === preset.to}
                  style:background={gradientOf(preset)} onclick={() => setBackdrop({ from: preset.from, to: preset.to, angle: preset.angle })}></button>
              {/each}
            </div>
            <div class="ap-card">
              <div class="ap-row">
                <span><strong>{tr("From", "De")}</strong><small>{chosen.from ?? tr("The surface color", "A cor da superfície")}</small></span>
                <AccentColorPicker value={chosen.from} fallback={canvas.color} readyColors={surfaceReady} showOpacity={false} fullRange {language} label={tr("Gradient start", "Início do gradiente")}
                  onValueChange={(color) => setBackdrop({ from: color })} onReset={() => setBackdrop({ from: undefined })} />
              </div>
              <div class="ap-row">
                <span><strong>{tr("To", "Até")}</strong><small>{chosen.to ?? tr("The surface, warmed by the accent", "A superfície, com o destaque")}</small></span>
                <AccentColorPicker value={chosen.to} fallback={accent} readyColors={[...surfaceReady, ...appearanceThemes.map((item) => item.accent)]} showOpacity={false} fullRange {language} label={tr("Gradient end", "Fim do gradiente")}
                  onValueChange={(color) => setBackdrop({ to: color })} onReset={() => setBackdrop({ to: undefined })} />
              </div>
              {#if backdrop.style === "linear"}
                <label class="ap-row">
                  <span><strong>{tr("Angle", "Ângulo")}</strong><small>{backdrop.angle}°</small></span>
                  <SettingSlider max={360} value={backdrop.angle} label={tr("Gradient angle", "Ângulo do gradiente")} oninput={(angle) => (live = { ...live, angle })} onchange={(angle) => setBackdrop({ angle })} />
                </label>
              {/if}
            </div>
            {#if adapted}<p class="ap-hint">{dark ? tr("These colors are light, so the dark mode shows them darker and text stays readable.", "Estas cores são claras: no modo escuro o Lume as escurece para o texto continuar legível.") : tr("These colors are dark, so the light mode shows them lighter and text stays readable.", "Estas cores são escuras: no modo claro o Lume as clareia para o texto continuar legível.")}</p>{/if}
          {:else if !phone}
            <div class="ap-card">
              <div class="ap-row">
                <span><strong>{tr("Solid color", "Cor sólida")}</strong><small>{ownCanvas ?? tr("Following the panels", "Seguindo os painéis")} · {canvas.opacity}%</small></span>
                <AccentColorPicker value={ownCanvas} opacity={canvas.opacity} fallback={canvas.color} readyColors={surfaceReady} minimumOpacity={35} fullRange {language} label={tr("Workspace background", "Fundo do Workspace")}
                  onValueChange={(color, opacity) => patch(dark ? { workspaceDarkBackgroundColor: color, workspaceDarkBackgroundOpacity: opacity } : { workspaceLightBackgroundColor: color, workspaceLightBackgroundOpacity: opacity })}
                  onReset={() => patch(dark ? { workspaceDarkBackgroundColor: undefined, workspaceDarkBackgroundOpacity: 96, workspaceBackgroundColor: undefined } : { workspaceLightBackgroundColor: undefined, workspaceLightBackgroundOpacity: 96 })} />
              </div>
            </div>
          {/if}
        </section>
        <section class="ap-section">
          <h3>{tr("Effects", "Efeitos")}</h3>
          <div class="ap-card">
            {#each effects as effect (effect.key)}
              <label class="ap-row">
                <span><strong>{effect.label}</strong><small>{backdrop[effect.key] ? `${backdrop[effect.key]}%` : effect.hint}</small></span>
                <SettingSlider value={backdrop[effect.key]} label={effect.label} oninput={(value) => (live = { ...live, [effect.key]: value })} onchange={(value) => setBackdrop({ [effect.key]: value })} />
              </label>
            {/each}
          </div>
        </section>
      {:else if active === "colors"}
        <section class="ap-section">
          <h3>{tr("Accent", "Destaque")}<small>{tr("Buttons, links and lights of the scene", "Botões, links e luzes do cenário")}</small></h3>
          <div class="ap-accents">
            <button class="auto" class:on={!attributes.accent} type="button" aria-pressed={!attributes.accent} title={tr("Follow the panels", "Seguir os painéis")} aria-label={tr("Follow the panels", "Seguir os painéis")} style:--chip={theme.accent} onclick={() => patch({ accentColor: undefined, accentOpacity: 100 })}>A</button>
            {#each accentChoices as color (color)}
              <button class:on={attributes.accent === color} type="button" aria-pressed={attributes.accent === color} aria-label={color} title={color} style:--chip={color} onclick={() => patch({ accentColor: color, accentOpacity: 100 })}></button>
            {/each}
          </div>
          <div class="ap-card">
            <div class="ap-row">
              <span><strong>{tr("Another color", "Outra cor")}</strong><small>{attributes.accent ? `${attributes.accent}${(preferences.accentOpacity ?? 100) < 100 ? ` · ${preferences.accentOpacity}%` : ""}` : tr("Following the panels", "Seguindo os painéis")}</small></span>
              <AccentColorPicker value={attributes.accent} opacity={preferences.accentOpacity} readyColors={appearanceThemes.map((item) => item.accent)} fallback={theme.accent} {language} label={tr("Accent color", "Cor de destaque")}
                onValueChange={(color, opacity) => patch({ accentColor: color, accentOpacity: opacity })} onReset={() => patch({ accentColor: undefined, accentOpacity: 100 })} />
            </div>
          </div>
        </section>
        <section class="ap-section">
          <h3>{tr("Panels", "Painéis")}<small>{dark ? tr("In the dark mode; the light one has its own", "No modo escuro; o claro tem os dele") : tr("In the light mode; the dark one has its own", "No modo claro; o escuro tem os dele")}</small></h3>
          <div class="ap-surfaces">
            {#each surfaces as surface (surface.id)}
              <button class:on={surface.on} type="button" aria-pressed={surface.on} onclick={() => patch(surface.change)}>
                <i data-appearance={surface.theme} style={surface.css}><b></b></i>{surface.label}
              </button>
            {/each}
          </div>
          {#if baseValue === "backdrop" && !gradient}<p class="ap-hint">{tr("With a solid background there is no color to take, so the panels follow the tint chosen last.", "Com o fundo sólido não há cor para tirar dele, então os painéis seguem o último tom escolhido.")}</p>{/if}
          {#if baseValue === "custom"}
            <div class="ap-card">
              {#each surfaceFields as field (field.key)}
                <div class="ap-row">
                  <span><strong>{field.label}</strong><small>{palette[field.key] ?? field.hint}</small></span>
                  <AccentColorPicker value={palette[field.key]} fallback={surfaceFallback(field.key)} readyColors={surfaceReady} showOpacity={false} fullRange {language} label={field.label}
                    onValueChange={(color) => setPalette(field.key, color)} onReset={() => setPalette(field.key, undefined)} />
                </div>
              {/each}
            </div>
          {/if}
        </section>
      {:else if active === "panels"}
        <section class="ap-section">
          <h3>{tr("Panel style", "Estilo dos painéis")}</h3>
          <div class="ap-panels" role="radiogroup" aria-label={tr("Panel style", "Estilo dos painéis")}>
            {#each panelStyles as item (item.value)}
              <button class:on={panelStyle === item.value} type="button" role="radio" aria-checked={panelStyle === item.value} onclick={() => patch({ panelStyle: item.value })}>
                <span class="ap-picture"><LookPreview preferences={shown} {dark} {wallpapers} panels={item.value} image={image?.shown ? image.url : ""} /></span>
                <span class="ap-name">{tr(item.label, item.labelPt)}</span><small>{tr(item.hint, item.hintPt)}</small>
              </button>
            {/each}
          </div>
          {#if panelStyle !== "solid"}
            <div class="ap-card">
              <label class="ap-row">
                <span><strong>{tr("Opacity", "Opacidade")}</strong><small>{normalizePanelOpacity(shown.panelOpacity)}%</small></span>
                <SettingSlider min={clearestPanel} step={2} value={normalizePanelOpacity(shown.panelOpacity)} label={tr("Panel opacity", "Opacidade dos painéis")} oninput={(value) => (liveOpacity = value)} onchange={(value) => { liveOpacity = null; patch({ panelOpacity: value }); }} />
              </label>
            </div>
            {#if !gradient && !pictured}<p class="ap-hint">{tr("There is nothing behind the panels yet. Pick a scene or a gradient to see through them.", "Ainda não há nada atrás dos painéis. Escolha um cenário ou um gradiente para ver através deles.")}</p>{/if}
          {/if}
        </section>
      {:else if active === "type" && typography}
        {@render typography()}
      {:else if active === "mascot"}
        <section class="ap-section">
          <h3>{tr("Mascot", "Mascote")}</h3>
          <div class="ap-mascots" role="radiogroup" aria-label={tr("Mascot", "Mascote")}>
            {#each mascots as item (item.id)}
              <button class:on={mascot === item.id} type="button" role="radio" aria-checked={mascot === item.id} onclick={() => patch({ mascot: item.id })}>
                <span class="ap-picture ap-stage"><EffortMascot tier={previewTier} variant={item.id} size={96} /></span>
                <span class="ap-name">{item.label}</span><small>{item.hint}</small>
              </button>
            {/each}
          </div>
          <p class="ap-hint">{phone
            ? tr("It lives at the top of your agents, in the scenes and on the empty screens.", "Ele aparece no topo dos agentes, nos cenários e nas telas vazias.")
            : tr("It shows up on the Orb, in the chat, in the scenes and on your phone, and rides the reasoning effort slider acting out each level.", "Ele aparece no Orb, no chat, nos cenários e no celular, e anda no seletor de esforço de raciocínio mudando a cada nível.")}</p>
        </section>
      {/if}
    </div>
  {/key}
</div>

<style>
  .appearance {
    --ap-text: var(--lume-ink-strong-light); --ap-muted: var(--lume-ink-muted-light); --ap-line: var(--lume-line-light); --ap-surface: var(--lume-surface-light); --ap-key: var(--lume-raised-light);
    --ap-card: color-mix(in srgb, var(--ap-text) 3.5%, transparent);
    min-width: 0; display: grid; gap: 16px; color: var(--ap-text); font: calc(12.5px * var(--ap-scale, 1))/1.4 var(--lume-font-ui, system-ui, sans-serif);
  }
  .appearance.dark {
    --ap-text: var(--lume-ink-strong-dark); --ap-muted: var(--lume-ink-muted-dark); --ap-line: var(--lume-line-dark); --ap-surface: var(--lume-surface-dark);
    --ap-key: color-mix(in srgb, var(--ap-text) 15%, var(--lume-raised-dark)); --ap-card: color-mix(in srgb, var(--ap-text) 4.5%, transparent);
  }
  .ap-top { position: sticky; z-index: 3; top: 0; display: grid; gap: 8px; }
  /* What scrolls by fades out before it reaches the tabs. */
  .ap-top::before { position: absolute; z-index: -1; inset: -10px -6px -12px; background: linear-gradient(var(--ap-panel, var(--ap-surface)) calc(100% - 14px), transparent); content: ""; pointer-events: none; }
  .ap-preview { position: relative; aspect-ratio: 230 / 66; overflow: hidden; border-radius: 13px; box-shadow: 0 0 0 1px var(--ap-line), 0 8px 18px -8px rgba(0, 0, 0, .3); }
  .ap-tabs { margin: 0 -4px; padding: 4px; display: flex; gap: 2px; border-radius: 15px; background: color-mix(in srgb, var(--ap-text) 6%, var(--ap-panel, var(--ap-surface))); }
  .ap-tabs button { flex: 1 1 0; min-width: 0; padding: 8px 2px 7px; display: grid; justify-items: center; gap: 4px; border: 0; border-radius: 11px; color: var(--ap-muted); background: transparent; font: inherit; font-size: calc(11px * var(--ap-scale, 1)); font-weight: 650; line-height: 1.2; cursor: pointer; transition: color 140ms ease, background 160ms ease, box-shadow 160ms ease; }
  .ap-tabs button:hover { color: var(--ap-text); }
  .ap-tabs button.on { color: var(--ap-text); background: var(--ap-key); box-shadow: 0 1px 4px rgba(0, 0, 0, .16); }
  .ap-tabs button.on :global(.settings-icon) { color: var(--ap-accent); }
  .ap-page { min-width: 0; display: grid; gap: 22px; }
  .ap-section { min-width: 0; display: grid; gap: 11px; }
  h3 { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 9px; color: var(--ap-text); font-size: calc(13px * var(--ap-scale, 1)); font-weight: 700; letter-spacing: -.005em; }
  h3 small { color: var(--ap-muted); font-size: calc(11px * var(--ap-scale, 1)); font-weight: 500; letter-spacing: 0; }
  .ap-hint { margin: 0; color: var(--ap-muted); font-size: calc(11.5px * var(--ap-scale, 1)); line-height: 1.5; }
  .ap-picture { position: relative; display: block; aspect-ratio: 190 / 107; overflow: hidden; border-radius: 11px; background: color-mix(in srgb, var(--ap-text) 6%, transparent); box-shadow: 0 0 0 1px var(--ap-line); transition: box-shadow 160ms ease, transform 220ms cubic-bezier(.16, 1, .3, 1); }
  .ap-name { min-width: 0; display: flex; align-items: center; justify-content: center; gap: 5px; font-size: calc(12px * var(--ap-scale, 1)); font-weight: 650; line-height: 1.25; }
  .ap-modes, .ap-panels, .ap-mascots { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 9px; }
  .ap-mascots { grid-template-columns: repeat(2, minmax(0, 1fr)); }
  .ap-looks { display: grid; grid-template-columns: repeat(2, minmax(0, 1fr)); gap: 14px 11px; }
  .ap-modes button, .ap-panels button, .ap-mascots button, .ap-look { width: 100%; min-width: 0; padding: 0; display: grid; align-content: start; gap: 7px; border: 0; color: var(--ap-muted); background: transparent; font: inherit; cursor: pointer; transition: color 140ms ease; }
  .ap-modes button:hover, .ap-panels button:hover, .ap-mascots button:hover, .ap-look:hover, .ap-page button.on { color: var(--ap-text); }
  .ap-page button:hover > .ap-picture { transform: translateY(-1.5px); }
  .ap-page button.on > .ap-picture { box-shadow: 0 0 0 2px var(--ap-panel, var(--ap-surface)), 0 0 0 4px var(--ap-accent); }
  .ap-panels small, .ap-mascots small { color: var(--ap-muted); font-size: calc(11px * var(--ap-scale, 1)); line-height: 1.35; text-align: center; }
  .ap-panels button, .ap-mascots button { gap: 3px; }
  .ap-panels .ap-name, .ap-mascots .ap-name { margin-top: 5px; }
  .ap-day { position: absolute; inset: 0; clip-path: polygon(0 0, 58% 0, 42% 100%, 0 100%); }
  .ap-look .ap-name { justify-content: flex-start; padding-left: 2px; }
  .ap-check { width: 16px; height: 16px; display: grid; place-items: center; border-radius: 50%; color: var(--ap-panel, var(--ap-surface)); background: var(--ap-accent); }
  .ap-own { position: relative; min-width: 0; }
  .ap-drop { position: absolute; top: 6px; right: 6px; width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 50%; color: #fff; background: rgba(0, 0, 0, .58); opacity: 0; cursor: pointer; transition: opacity 140ms ease; }
  .ap-own:hover .ap-drop, .ap-drop:focus-visible { opacity: 1; }
  @media (hover: none) { .ap-drop { opacity: 1; } }
  .ap-card { min-width: 0; overflow: hidden; border: 1px solid var(--ap-line); border-radius: 14px; background: var(--ap-card); }
  .ap-row { min-height: 54px; padding: 8px 13px; display: flex; align-items: center; justify-content: space-between; gap: 14px; }
  .ap-row + .ap-row { border-top: 1px solid var(--ap-line); }
  .ap-row > span { min-width: 0; display: grid; gap: 2px; }
  .ap-row strong { font-size: calc(12.5px * var(--ap-scale, 1)); font-weight: 650; }
  .ap-row small { overflow: hidden; color: var(--ap-muted); font-size: calc(11px * var(--ap-scale, 1)); text-overflow: ellipsis; }
  .ap-styles { display: grid; grid-template-columns: repeat(4, minmax(0, 1fr)); gap: 9px; }
  .ap-styles button, .ap-surfaces button { min-width: 0; padding: 0; display: grid; gap: 6px; border: 0; color: var(--ap-muted); background: transparent; font: inherit; font-size: calc(11px * var(--ap-scale, 1)); font-weight: 650; line-height: 1.2; text-align: center; cursor: pointer; transition: color 140ms ease; }
  .ap-styles button:hover, .ap-surfaces button:hover { color: var(--ap-text); }
  .ap-styles i, .ap-surfaces i { display: block; height: 38px; border-radius: 10px; box-shadow: 0 0 0 1px var(--ap-line); transition: box-shadow 160ms ease; }
  .ap-styles button.on i, .ap-surfaces button.on i { box-shadow: 0 0 0 2px var(--ap-panel, var(--ap-surface)), 0 0 0 4px var(--ap-accent); }
  .ap-gradients { display: grid; grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 8px; }
  .ap-gradients button { height: 34px; padding: 0; border: 0; border-radius: 9px; box-shadow: 0 0 0 1px var(--ap-line); cursor: pointer; transition: box-shadow 160ms ease, transform 200ms cubic-bezier(.16, 1, .3, 1); }
  .ap-gradients button:hover { transform: translateY(-1px); }
  .ap-gradients button.on { box-shadow: 0 0 0 2px var(--ap-panel, var(--ap-surface)), 0 0 0 4px var(--ap-accent); }
  .ap-accents { display: grid; grid-template-columns: repeat(9, minmax(0, 1fr)); gap: 10px 4px; justify-items: center; }
  .ap-accents button { width: 27px; height: 27px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 50%; color: rgba(0, 0, 0, .72); background: var(--chip); box-shadow: inset 0 0 0 1px rgba(255, 255, 255, .16); font: 750 12px/1 var(--lume-font-ui, system-ui, sans-serif); cursor: pointer; transition: box-shadow 160ms ease, transform 200ms cubic-bezier(.34, 1.4, .64, 1); }
  .ap-accents button:hover { transform: scale(1.12); }
  .ap-accents button.on { box-shadow: 0 0 0 3px var(--ap-panel, var(--ap-surface)), 0 0 0 5px var(--chip); }
  .ap-surfaces { display: grid; grid-template-columns: repeat(5, minmax(0, 1fr)); gap: 12px 9px; }
  .ap-surfaces i { --s-side: var(--lume-sidebar-light); --s-panel: var(--lume-surface-light); --s-card: var(--lume-raised-light); position: relative; height: 44px; overflow: hidden; background: linear-gradient(90deg, var(--s-side) 0 30%, var(--s-panel) 30%); }
  .dark .ap-surfaces i { --s-side: var(--lume-sidebar-dark); --s-panel: var(--lume-surface-dark); --s-card: var(--lume-raised-dark); }
  .ap-surfaces i::before { position: absolute; inset: 8px 7px auto 41%; height: 10px; border-radius: 3.5px; background: color-mix(in srgb, var(--ap-accent) 42%, var(--s-card)); content: ""; }
  .ap-surfaces i::after { position: absolute; inset: auto 7px 8px 41%; height: 12px; border-radius: 4px; background: var(--s-card); box-shadow: 0 0 0 .5px var(--ap-line); content: ""; }
  .ap-surfaces b { position: absolute; top: 9px; left: 7px; width: 6px; height: 6px; border-radius: 2px; background: var(--ap-accent); box-shadow: 0 9px 0 color-mix(in srgb, var(--ap-text) 26%, transparent), 0 18px 0 color-mix(in srgb, var(--ap-text) 26%, transparent); }
  .ap-stage { display: grid; place-items: end center; padding-bottom: 7px; background: radial-gradient(70% 34% at 50% 92%, color-mix(in srgb, var(--ap-accent) 24%, transparent), transparent), color-mix(in srgb, var(--ap-text) 5%, transparent); }
  /* On the phone the options stand over the scene itself, held upright like the phone. */
  .phone { --ap-scale: 1.14; --ap-card: color-mix(in srgb, var(--lume-raised-light) 80%, transparent); font-family: inherit; }
  .phone.dark { --ap-card: color-mix(in srgb, var(--lume-raised-dark) 82%, transparent); }
  .phone .ap-top::before { display: none; }
  .phone .ap-tabs { margin: 0; border: 1px solid var(--ap-line); border-radius: 17px; background: color-mix(in srgb, var(--ap-surface) 78%, transparent); -webkit-backdrop-filter: blur(20px) saturate(160%); backdrop-filter: blur(20px) saturate(160%); }
  .phone .ap-tabs button { padding: 9px 2px 8px; border-radius: 13px; }
  .phone .ap-row { min-height: 60px; }
  .phone .ap-looks { grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 16px 11px; }
  .phone .ap-look .ap-picture { aspect-ratio: 90 / 160; border-radius: 15px; }
  .phone .ap-modes .ap-picture { aspect-ratio: 1; border-radius: 15px; }
  .phone .ap-accents { grid-template-columns: repeat(6, minmax(0, 1fr)); gap: 13px 6px; }
  .phone .ap-accents button { width: 36px; height: 36px; }
  .phone .ap-gradients button { height: 44px; border-radius: 12px; }
  .phone .ap-styles i { height: 48px; border-radius: 12px; }
  .phone .ap-surfaces { grid-template-columns: repeat(4, minmax(0, 1fr)); }
  .phone .ap-drop { width: 30px; height: 30px; }
  button:focus-visible { outline: 2px solid var(--ap-accent); outline-offset: 3px; }
  @media (max-width: 400px) { .ap-surfaces { grid-template-columns: repeat(4, minmax(0, 1fr)); } }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
