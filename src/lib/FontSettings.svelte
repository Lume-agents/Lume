<script lang="ts">
  import type { Preferences } from "$lib/domain";
  import { codeFonts, customFamily, registerCustomFont, uiFonts, type CustomFont, type FontChoice } from "$lib/fonts";
  import type { Language } from "$lib/i18n";
  import { interfaceScales, normalizeInterfaceScale } from "$lib/interfaceScale";
  import LumeIcon from "$lib/LumeIcon.svelte";
  import SettingSlider from "$lib/SettingSlider.svelte";

  type Target = "uiFont" | "codeFont";

  /** The Text section of the appearance settings: each font is shown written in itself. It uses the `--ap-*` colors. */
  let { preferences, language, fonts = [], onpatch, onimport, onremove, sizes = false }: {
    preferences: Pick<Preferences, "uiFont" | "codeFont" | "interfaceScale">;
    language: Language;
    /** The fonts the user imported. */
    fonts?: CustomFont[];
    onpatch: (patch: Partial<Preferences>) => unknown;
    onimport?: (target: Target) => unknown;
    onremove?: (font: CustomFont) => unknown;
    /** Whether the size of the interface is offered too. */
    sizes?: boolean;
  } = $props();

  const tr = (english: string, portuguese: string) => (language === "pt-BR" ? portuguese : english);
  const scale = $derived(normalizeInterfaceScale(preferences.interfaceScale));
  let dragged = $state<number | null>(null);

  // An imported font has to be loaded before its name can be written in it.
  $effect(() => { for (const font of fonts) void registerCustomFont(font.id); });
  const groups = $derived<Array<{ target: Target; title: string; hint: string; specimen: string; fallback: string; choices: Array<FontChoice & { custom?: CustomFont }> }>>([
    { target: "uiFont", title: tr("Interface", "Interface"), hint: tr("Menus, buttons and chats", "Menus, botões e conversas"), specimen: "Aa", fallback: "Inter, system-ui, sans-serif", choices: uiFonts },
    { target: "codeFont", title: tr("Code and terminal", "Código e terminal"), hint: tr("Diffs, code blocks and terminals", "Diffs, blocos de código e terminais"), specimen: "{ 0O }", fallback: "ui-monospace, monospace", choices: codeFonts },
  ].map((group) => ({
    ...group, target: group.target as Target,
    choices: [...group.choices, ...fonts.map((font) => ({ value: `custom:${font.id}`, label: font.name, labelPt: font.name, stack: `"${customFamily(font.id)}"`, custom: font }))],
  })));
</script>

{#if sizes}
  <section>
    <h3>{tr("Size", "Tamanho")}<small>{tr("Of the whole interface", "De toda a interface")}</small></h3>
    <label class="size">
      <i aria-hidden="true">A</i>
      <SettingSlider min={interfaceScales[0]} max={interfaceScales[interfaceScales.length - 1]} step={10} value={scale} label={tr("Interface size", "Tamanho da interface")} oninput={(value) => (dragged = value)} onchange={(value) => { dragged = null; onpatch({ interfaceScale: value }); }} />
      <i class="large" aria-hidden="true">A</i>
      <output>{dragged ?? scale}%{(dragged ?? scale) === 100 ? ` · ${tr("default", "padrão")}` : ""}</output>
    </label>
  </section>
{/if}
{#each groups as group (group.target)}
  <section>
    <h3>{group.title}<small>{group.hint}</small></h3>
    <div class="fonts" role="radiogroup" aria-label={group.title}>
      {#each group.choices as choice (choice.value)}
        {@const on = (preferences[group.target] || "default") === choice.value}
        <div class="font">
          <button class:on type="button" role="radio" aria-checked={on} onclick={() => onpatch({ [group.target]: choice.value })}>
            <span class="specimen" class:code={group.target === "codeFont"} style:font-family={choice.stack ?? group.fallback}>{group.specimen}</span>
            <span class="name">{tr(choice.label, choice.labelPt)}</span>
          </button>
          {#if choice.custom && onremove}
            <button class="remove" type="button" aria-label={tr(`Remove ${choice.label}`, `Remover ${choice.label}`)} title={tr("Remove this font", "Remover esta fonte")} onclick={() => choice.custom && onremove(choice.custom)}><LumeIcon name="close" size={11} /></button>
          {/if}
        </div>
      {/each}
      {#if onimport}
        <div class="font"><button class="import" type="button" onclick={() => onimport(group.target)}><span class="specimen"><LumeIcon name="plus" size={18} /></span><span class="name">{tr("Import", "Importar")}</span></button></div>
      {/if}
    </div>
  </section>
{/each}

<style>
  section { min-width: 0; display: grid; gap: 11px; }
  h3 { margin: 0; display: flex; flex-wrap: wrap; align-items: baseline; gap: 2px 9px; color: var(--ap-text); font-size: calc(13px * var(--ap-scale, 1)); font-weight: 700; letter-spacing: -.005em; }
  h3 small { color: var(--ap-muted); font-size: calc(11px * var(--ap-scale, 1)); font-weight: 500; letter-spacing: 0; }
  .size { min-height: 54px; padding: 8px 14px; display: flex; align-items: center; gap: 12px; border: 1px solid var(--ap-line); border-radius: 14px; background: var(--ap-card); }
  .size :global(.setting-slider) { width: auto; min-width: 0; flex: 1 1 auto; }
  .size i { color: var(--ap-muted); font-size: calc(12px * var(--ap-scale, 1)); font-style: normal; font-weight: 700; }
  .size .large { font-size: calc(19px * var(--ap-scale, 1)); }
  .size output { min-width: 86px; color: var(--ap-text); font-size: calc(11.5px * var(--ap-scale, 1)); font-variant-numeric: tabular-nums; font-weight: 650; text-align: right; }
  .fonts { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 9px; }
  .font { position: relative; min-width: 0; }
  .font > button:first-child { width: 100%; height: 82px; padding: 10px 8px 9px; display: grid; grid-template-rows: 1fr auto; justify-items: center; align-items: center; gap: 4px; border: 0; border-radius: 12px; color: var(--ap-muted); background: var(--ap-card); box-shadow: 0 0 0 1px var(--ap-line); font: inherit; cursor: pointer; transition: color 140ms ease, box-shadow 160ms ease, transform 200ms cubic-bezier(.16, 1, .3, 1); }
  .font > button:first-child:hover { color: var(--ap-text); transform: translateY(-1px); }
  .font > button.on { color: var(--ap-text); box-shadow: 0 0 0 2px var(--ap-panel, var(--ap-surface)), 0 0 0 4px var(--ap-accent); }
  .specimen { color: var(--ap-text); font-size: calc(26px * var(--ap-scale, 1)); font-weight: 500; letter-spacing: -.02em; line-height: 1; }
  .specimen.code { font-size: calc(17px * var(--ap-scale, 1)); letter-spacing: 0; }
  .name { max-width: 100%; overflow: hidden; font-size: calc(11.5px * var(--ap-scale, 1)); font-weight: 650; text-overflow: ellipsis; white-space: nowrap; }
  :global(.appearance.phone) .name { white-space: normal; line-height: 1.2; text-align: center; text-wrap: balance; }
  .font > button.import { background: transparent; box-shadow: none; outline: 1.5px dashed color-mix(in srgb, var(--ap-text) 24%, transparent); outline-offset: -1.5px; }
  .import .specimen { color: inherit; }
  .remove { position: absolute; top: 5px; right: 5px; width: 22px; height: 22px; padding: 0; display: grid; place-items: center; border: 0; border-radius: 50%; color: #fff; background: rgba(0, 0, 0, .58); opacity: 0; cursor: pointer; transition: opacity 140ms ease; }
  .font:hover .remove, .remove:focus-visible { opacity: 1; }
  @media (hover: none) { .remove { opacity: 1; } }
  .font > button:first-child:focus-visible, .remove:focus-visible { outline: 2px solid var(--ap-accent); outline-offset: 3px; }
  @media (prefers-reduced-motion: reduce) { * { transition: none !important; } }
</style>
