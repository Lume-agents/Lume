import type { SceneFactory } from "./scene";
import type { WallpaperSceneId } from "./settings";

export interface WallpaperScene {
  id: WallpaperSceneId;
  label: string;
  labelPt: string;
  /** What the picture does while agents work, for its tooltip. */
  hint: string;
  hintPt: string;
  /** The moment shown when the picture stands still, in seconds. */
  poster: number;
  load: () => Promise<{ default: SceneFactory }>;
}

/** Every live wallpaper, in the order the settings show them. A scene is only loaded once it is drawn. */
export const wallpaperScenes: WallpaperScene[] = [
  { id: "studio", label: "Room", labelPt: "Quarto", hint: "Types along with your agents", hintPt: "Digita junto com os agentes", poster: 52, load: () => import("./scenes/studio") },
  { id: "skyline", label: "City", labelPt: "Cidade", hint: "More windows light up while agents work", hintPt: "Mais janelas acendem enquanto os agentes trabalham", poster: 52, load: () => import("./scenes/skyline") },
  { id: "ridge", label: "Mountains", labelPt: "Serra", hint: "The cabin's fire grows while agents work", hintPt: "A lareira da cabana cresce enquanto os agentes trabalham", poster: 41, load: () => import("./scenes/ridge") },
  { id: "coast", label: "Lighthouse", labelPt: "Farol", hint: "The beam gets brighter while agents work", hintPt: "O facho fica mais forte enquanto os agentes trabalham", poster: 52, load: () => import("./scenes/coast") },
  { id: "camp", label: "Camp", labelPt: "Acampamento", hint: "The fire grows while agents work", hintPt: "A fogueira cresce enquanto os agentes trabalham", poster: 41, load: () => import("./scenes/camp") },
  { id: "orbit", label: "Orbit", labelPt: "Órbita", hint: "One satellite for each agent at work", hintPt: "Um satélite para cada agente trabalhando", poster: 41, load: () => import("./scenes/orbit") },
  { id: "pond", label: "Koi pond", labelPt: "Lago das carpas", hint: "More ripples on the water while agents work", hintPt: "A água se agita enquanto os agentes trabalham", poster: 52, load: () => import("./scenes/pond") },
  { id: "aurora", label: "Aurora", labelPt: "Aurora", hint: "The curtains brighten while agents work", hintPt: "As cortinas de luz crescem enquanto os agentes trabalham", poster: 74, load: () => import("./scenes/aurora") },
  { id: "valley", label: "Lost valley", labelPt: "Vale perdido", hint: "The volcano wakes up while agents work", hintPt: "O vulcão acorda enquanto os agentes trabalham", poster: 90, load: () => import("./scenes/valley") },
  { id: "contours", label: "Contours", labelPt: "Relevo", hint: "The lines light up while agents work", hintPt: "As linhas acendem enquanto os agentes trabalham", poster: 68, load: () => import("./scenes/contours") },
];
