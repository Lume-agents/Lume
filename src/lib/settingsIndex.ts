import type { AppearanceTab } from "$lib/appearanceTabs";

/** The pages of the Workspace settings. */
export type SettingsPage = "appearance" | "preferences" | "agents" | "companions" | "externalDetectors" | "shortcuts" | "projectProfiles" | "remoteComputers" | "mobileAccess";

/** One setting that can be searched for: `label` is written on the page as it is here, and `words` are other names people try. */
export interface SettingsEntry { page: SettingsPage; tab?: AppearanceTab; label: string; labelPt: string; words?: string }

const entry = (page: SettingsPage, label: string, labelPt: string, words = "", tab?: AppearanceTab): SettingsEntry => ({ page, label, labelPt, words, tab });

export const settingsEntries: SettingsEntry[] = [
  entry("appearance", "Mode", "Modo", "dark light night day theme automatic system escuro claro noite dia tema automatico sistema", "looks"),
  entry("appearance", "Looks", "Visuais", "theme preset ready visual tema pronto", "looks"),
  entry("appearance", "Scene", "Cenário", "live wallpaper background picture image pixel papel de parede vivo fundo imagem foto animado", "scene"),
  entry("appearance", "Background color", "Cor do fundo", "gradient solid linear radial mesh gradiente degrade solido malha", "scene"),
  entry("appearance", "Effects", "Efeitos", "glow grain vignette brilho granulado vinheta", "scene"),
  entry("appearance", "Accent", "Destaque", "accent color cor de destaque botoes links", "colors"),
  entry("appearance", "Panels", "Painéis", "surface tint graphite black slate white gray beige custom superficie tom grafite preto ardosia branco cinza bege personalizado", "colors"),
  entry("appearance", "Panel style", "Estilo dos painéis", "glass floating solid transparency opacity vidro flutuantes solidos transparencia opacidade", "panels"),
  entry("appearance", "Size", "Tamanho", "interface scale zoom escala tamanho da interface letra", "type"),
  entry("appearance", "Interface", "Interface", "font typography fonte tipografia letra inter plex serif", "type"),
  entry("appearance", "Code and terminal", "Código e terminal", "font mono fonte jetbrains fira", "type"),
  entry("appearance", "Mascot", "Mascote", "dino classic new lume classico novo", "mascot"),
  entry("preferences", "Language", "Idioma", "english portuguese ingles portugues"),
  entry("preferences", "Open Lume as", "Abrir o Lume como", "startup orb workspace inicio abertura"),
  entry("preferences", "Open sessions in", "Abrir sessões em", "terminal vs code launch destino"),
  entry("preferences", "Start with the system", "Iniciar com o sistema", "autostart login boot ligar"),
  entry("preferences", "Keep the computer awake", "Manter o computador acordado", "sleep suspend energy power idle suspender dormir energia hibernar"),
  entry("preferences", "Keep awake on battery", "Manter acordado na bateria", "sleep suspend power laptop suspender dormir energia notebook"),
  entry("preferences", "Stream agent messages", "Mensagens em Stream", "typing live digitando"),
  entry("preferences", "Always show reply time", "Sempre mostrar o horário da resposta", "hour clock hora"),
  entry("preferences", "Confirm chat handoffs", "Confirmar handoffs entre chats", "delegate mention delegar mencao"),
  entry("preferences", "History", "Histórico", "retention days retencao dias"),
  entry("preferences", "Composer triggers", "Gatilhos do composer", "symbols mention files commands simbolos marcar arquivos comandos"),
  entry("preferences", "Context & compaction", "Contexto e compactação", "tokens warning compact aviso limite"),
  entry("preferences", "Desktop notifications", "Notificações no desktop", "alerts popup alertas avisos"),
  entry("preferences", "Subtle sounds", "Sons sutis", "audio som"),
  entry("preferences", "Sound volume", "Volume dos sons", "audio som"),
  entry("preferences", "Show over fullscreen", "Sobre tela cheia", "orb always on top sempre visivel"),
  entry("preferences", "Monitor", "Monitor", "display screen tela"),
  entry("preferences", "Workspace tour", "Tour do Workspace", "guide help guia ajuda"),
  entry("preferences", "Workflow tour", "Tour do workflow", "guide help board guia ajuda"),
  entry("agents", "Oh My Pi idle timeout", "Tempo limite de inatividade do Oh My Pi", "omp close fechar"),
  entry("companions", "Browsers", "Navegadores", "chrome firefox edge extension extensao"),
  entry("shortcuts", "Open Lume", "Abrir o Lume", "hotkey tecla atalho"),
  entry("shortcuts", "Command palette", "Paleta de comandos", "hotkey tecla atalho busca"),
  entry("shortcuts", "New session", "Nova sessão", "hotkey tecla atalho"),
  entry("shortcuts", "Terminals", "Terminais", "hotkey tecla atalho whiteboard"),
  entry("projectProfiles", "Permission preset", "Preset de permissão", "plan read only full access permissoes"),
  entry("projectProfiles", "Approval policy", "Política de aprovação", "untrusted on request never"),
  entry("projectProfiles", "Preferred agents", "Agentes preferidos", "claude codex opencode"),
  entry("mobileAccess", "Local network access", "Acesso na rede local", "phone wifi celular"),
  entry("mobileAccess", "Access outside local network (Relay)", "Acesso fora da rede local (Relay)", "phone internet mobile data celular 4g 5g dados moveis"),
];

/** Other names for whole pages. */
export const pageWords: Record<SettingsPage, string> = {
  appearance: "look theme colors visual tema cores fundo",
  preferences: "general geral",
  agents: "claude codex opencode antigravity omp integrations cli integracoes conectar",
  companions: "vs code vscode browser chrome extension navegador extensao",
  externalDetectors: "manifest json plugin cli manifesto",
  shortcuts: "keyboard hotkeys keys teclado teclas",
  projectProfiles: "project folder projeto pasta",
  remoteComputers: "pairing link relay authenticator pareamento autenticador outro pc computador",
  mobileAccess: "phone android qr code pair celular telefone parear relay",
};

const plain = (text: string) => text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();

/** The settings where every word of the query starts a word of the label or of its other names; matches in the label come first. */
export function findSettings<Item extends { label: string; words: string }>(items: Item[], query: string): Item[] {
  const wanted = plain(query).split(/\s+/).filter(Boolean);
  if (!wanted.length) return [];
  const starts = (text: string, word: string) => plain(text).split(/[^\p{L}\p{N}]+/u).some((part) => part.startsWith(word));
  return items
    .map((item) => ({ item, named: wanted.filter((word) => starts(item.label, word)).length, found: wanted.every((word) => starts(`${item.label} ${item.words}`, word)) }))
    .filter(({ found }) => found)
    .sort((a, b) => b.named - a.named)
    .map(({ item }) => item);
}
