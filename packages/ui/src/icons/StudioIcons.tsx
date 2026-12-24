import * as React from "react";
import "./studio-icons-motion.css";

export type StudioIconName =
  "extrude" |
  "bevel" |
  "loft" |
  "revolve" |
  "subdivide" |
  "loop-cut" |
  "mirror" |
  "cloner" |
  "sweep" |
  "shell" |
  "sketch" |
  "spin-screw" |
  "array-grid" |
  "lattice" |
  "solidify" |
  "shrinkwrap" |
  "knife" |
  "knife-project" |
  "inset" |
  "bridge" |
  "merge-weld" |
  "weld-distance" |
  "smooth" |
  "decimate" |
  "fill-cap" |
  "edge-slide" |
  "vertex-slide" |
  "rip-edge" |
  "dissolve" |
  "split-mesh" |
  "separate" |
  "join-mesh" |
  "pivot-origin" |
  "move" |
  "rotate" |
  "scale" |
  "gizmo-toggle" |
  "select-vertex" |
  "select-edge" |
  "select-face" |
  "select-box" |
  "select-circle" |
  "align-objects" |
  "distribute" |
  "proportional-edit" |
  "magnet-snap" |
  "invert-select" |
  "flip-normals" |
  "sculpt" |
  "weight-paint" |
  "sculpt-draw" |
  "sculpt-grab" |
  "sculpt-smooth" |
  "sculpt-inflate" |
  "sculpt-pinch" |
  "sculpt-flatten" |
  "clay-strips" |
  "sculpt-mask" |
  "dyntopo" |
  "voxel-remesh" |
  "uv-unwrap" |
  "normal-map" |
  "noise-map" |
  "bake-texture" |
  "pack-islands" |
  "average-islands" |
  "uv-seam" |
  "uv-pin" |
  "uv-relax" |
  "project-view" |
  "smart-uv" |
  "checker-map" |
  "shader-node" |
  "base-color" |
  "roughness" |
  "metalness" |
  "emission" |
  "opacity" |
  "node-mix" |
  "node-add" |
  "node-multiply" |
  "image-texture" |
  "gradient" |
  "voronoi" |
  "musgrave" |
  "ambient-occlusion" |
  "displacement" |
  "transmission" |
  "subsurface" |
  "clearcoat" |
  "anisotropy" |
  "material-preview" |
  "area-light" |
  "spot-light" |
  "hdri-dome" |
  "render-region" |
  "denoiser" |
  "point-light" |
  "sun-light" |
  "ies-light" |
  "portal-light" |
  "light-group" |
  "volume-scatter" |
  "fog-atmosphere" |
  "caustics" |
  "motion-blur" |
  "depth-pass" |
  "normal-pass" |
  "cryptomatte" |
  "render-samples" |
  "adaptive-sampling" |
  "denoise-quality" |
  "render-settings" |
  "output-image" |
  "rendered-view" |
  "render-queue" |
  "aperture" |
  "depth-of-field" |
  "camera" |
  "ortho-persp" |
  "camera-view" |
  "focal-length" |
  "focus-distance" |
  "sensor-size" |
  "safe-frame" |
  "comp-guides" |
  "camera-track" |
  "ortho-views" |
  "local-view" |
  "isolate" |
  "xray-mode" |
  "overlays" |
  "orbit-view" |
  "pan-hand" |
  "frame-selected" |
  "split-viewport" |
  "keyframe" |
  "graph-editor" |
  "timeline" |
  "dope-sheet" |
  "armature" |
  "pose-mode" |
  "rig-ik" |
  "rig-fk" |
  "pole-target" |
  "constraint" |
  "driver" |
  "shape-key" |
  "nla-tracks" |
  "bake-anim" |
  "pose-library" |
  "mirror-pose" |
  "particles" |
  "track-matte" |
  "onion-skin" |
  "rigid-body" |
  "cloth" |
  "fluid" |
  "smoke-fire" |
  "force-field" |
  "collision" |
  "sim-cache" |
  "bake-sim" |
  "glare" |
  "defocus" |
  "vector-blur" |
  "chroma-key" |
  "vfx-tracker" |
  "stabilize" |
  "roto" |
  "premultiply" |
  "alpha-over" |
  "curves-tone" |
  "color-wheels" |
  "razor-blade" |
  "ripple-trim" |
  "playhead" |
  "waveform" |
  "transition" |
  "speed-remap" |
  "nest-clip" |
  "nle-slip" |
  "nle-slide" |
  "roll-edit" |
  "nle-lift" |
  "nle-extract" |
  "nle-overwrite" |
  "nle-insert" |
  "multicam" |
  "video-scopes" |
  "media-proxy" |
  "conform" |
  "play" |
  "pause" |
  "loop-playback" |
  "timeline-marker" |
  "pen-tool" |
  "boolean-union" |
  "boolean-subtract" |
  "frame-artboard" |
  "auto-layout" |
  "component" |
  "mask-clip" |
  "snap-grid" |
  "histogram" |
  "eyedropper" |
  "lasso-select" |
  "magic-wand" |
  "clone-stamp" |
  "healing-patch" |
  "pathfinder" |
  "offset-path" |
  "simplify-path" |
  "join-paths" |
  "text-type" |
  "layout-constraints" |
  "variants" |
  "prototype" |
  "group" |
  "ungroup" |
  "undo" |
  "redo" |
  "save" |
  "export" |
  "import" |
  "duplicate" |
  "delete" |
  "visibility" |
  "lock" |
  "search" |
  "filter" |
  "sort" |
  "preferences" |
  "hotkeys" |
  "measure" |
  "annotate" |
  "bookmark" |
  "collection" |
  "outliner" |
  "properties" |
  "modifier-stack" |
  "multires" |
  "apply" |
  "clear" |
  "sculta" |
  "hullyeah" |
  "bonedry" |
  "jolteon" |
  "rootcause" |
  "clipen" |
  "planner" |
  "solid" |
  "wireframe" |
  "splat" |
  "sdf" |
  "soft-body";

export type StudioIconVariant = "rounded" | "sharp";
export type StudioIconAnimate = "none" | "hover" | "active";

export interface StudioIconProps extends Omit<React.SVGProps<SVGSVGElement>, "color"> {
  name: StudioIconName;
  variant?: StudioIconVariant;
  size?: number | string;
  color?: string;
  animate?: StudioIconAnimate;
}

export const STUDIO_ICON_MOTION: Record<StudioIconName, string> = {
  "extrude": "Extruded prism stretches upward cleanly from its base",
  "bevel": "Chamfer corner guide ticks inward along the 45\u00b0 cut",
  "loft": "Lofted surface stretches gently along its vertical profile axis",
  "revolve": "Lathe profile sweeps around the center revolution axis",
  "subdivide": "Subdivided top-right quad scales crisply within the mesh",
  "loop-cut": "Edge-loop cut plane slides right across the quad",
  "mirror": "Mirrored half reflects outward from the symmetry axis",
  "cloner": "Stepped clone slices fan rightward from source prism",
  "sweep": "Swept profile glides forward along guide rail",
  "shell": "Inner cavity wall contracts cleanly inside outer shell",
  "sketch": "Drafting pencil glides smoothly across 2D sketch plane",
  "spin-screw": "Helical turns advance upward along the screw axis",
  "array-grid": "Matrix array cells expand outward in staggered sequence",
  "lattice": "Deformation cage shears gently across its wavy spline grid",
  "solidify": "Thickened slab lifts cleanly off the base plane",
  "shrinkwrap": "Projected mesh arrow snaps downward onto target surface",
  "knife": "Knife blade slices cleanly along the 45\u00b0 cut line",
  "knife-project": "Stencil profile projects straight down onto target mesh",
  "inset": "Inner face contracts inward along corner bevel rails",
  "bridge": "Bridge rails expand cleanly between opposing edge loops",
  "merge-weld": "Incoming vertices pull cleanly into the welded core",
  "weld-distance": "Nearby vertices pull together inside the threshold radius",
  "smooth": "Smoothed spline relaxes smoothly away from faceted corner",
  "decimate": "Dense triangulated half simplifies smoothly toward reduced quad",
  "fill-cap": "Solid cap lid seats cleanly down into open 3D rim",
  "edge-slide": "Interior edge glides right along the quad faces",
  "vertex-slide": "Active vertex glides cleanly along its adjacent edge",
  "rip-edge": "Torn mesh halves peel apart cleanly from center seam",
  "dissolve": "Interior seam dashes dissolve cleanly inside the merged n-gon",
  "split-mesh": "Split halves separate cleanly along the center plane",
  "separate": "Detached sub-mesh lifts cleanly up-right from parent object",
  "join-mesh": "Two meshes lock inward toward their shared join origin",
  "pivot-origin": "Crosshair axis arms tuck inward as pivot reticle rotates 45\u00b0",
  "move": "Four-way translate arrows pulse outward along X and Y axes",
  "rotate": "Rotation arc sweeps smoothly clockwise around pivot core",
  "scale": "Scale handle extends diagonally outward from base cube",
  "gizmo-toggle": "Triad XYZ manipulator axes expand cleanly from origin",
  "select-vertex": "Corner vertex points pulse outward cleanly",
  "select-edge": "Selected top edge lifts cleanly off the quad frame",
  "select-face": "Active polygon face expands cleanly inside the boundary",
  "select-box": "Marquee selection corners expand crisply outward",
  "select-circle": "Brush selection ring rotates subtly around center cursor",
  "align-objects": "Blocks snap cleanly leftward onto the alignment rail",
  "distribute": "Outer guide rails balance smoothly around center element",
  "proportional-edit": "Falloff curve and apex vertex lift smoothly with soft influence",
  "magnet-snap": "Magnetic horseshoe pulls crisply upward toward snap target",
  "invert-select": "Selection polarity flips cleanly inside marquee bounds",
  "flip-normals": "Opposing surface normal vectors push cleanly off polygon plane",
  "sculpt": "Stylus pivots gently while clay ridge lifts underneath",
  "weight-paint": "Concentric falloff rings pulse outward from center",
  "sculpt-draw": "Clay surface rises cleanly beneath upward draw stroke",
  "sculpt-grab": "Clay crest pulls forward along diagonal grab vector",
  "sculpt-smooth": "Bumpy clay wave flattens smoothly toward baseline",
  "sculpt-inflate": "Central volume expands radially outward",
  "sculpt-pinch": "Opposing contours pinch inward toward the crease line",
  "sculpt-flatten": "Flattening plane presses downward onto clay surface",
  "clay-strips": "Layered clay strips stagger smoothly across the stroke",
  "sculpt-mask": "Hatched mask region shifts cleanly across clay surface",
  "dyntopo": "Adaptive triangle topology subdivides cleanly inside boundary",
  "voxel-remesh": "Detached voxel block seats cleanly into stepped volume",
  "uv-unwrap": "Checker UV islands settle inward in staggered sequence",
  "normal-map": "Surface normal vector shoots upward off the plane",
  "noise-map": "Procedural wave bands breathe apart vertically inside the tile",
  "bake-texture": "3D mesh projects downward onto flat UV bake tray",
  "pack-islands": "UV islands pack tightly inward inside 0-1 tile",
  "average-islands": "Islands equalize smoothly to matching texel scale",
  "uv-seam": "Stitched UV cut seam pulses cleanly between split panels",
  "uv-pin": "Angled UV pin presses firmly down into vertex anchor",
  "uv-relax": "Distorted UV grid relaxes outward toward even squares",
  "project-view": "Camera view quad projects outward from viewport lens",
  "smart-uv": "Auto-unwrap star rotates 45\u00b0 as smart UV islands split",
  "checker-map": "Checkerboard quadrants settle cleanly inside UV tile",
  "shader-node": "Specular highlight orbits inside socketed shader node",
  "base-color": "Pigment droplet settles cleanly with specular highlight",
  "roughness": "Microfacet scatter rays fan gently above rough surface",
  "metalness": "Metallic specular sheen glides diagonally across surface",
  "emission": "Emissive rays radiate outward from glowing core",
  "opacity": "Alpha transparency split shifts cleanly across surface",
  "node-mix": "Blended channels overlap smoothly toward center mix",
  "node-add": "Additive plus operator pulses crisply inside node frame",
  "node-multiply": "Multiply cross rotates gently inside node tile",
  "image-texture": "Texture sun core shifts cleanly above horizon ridges",
  "gradient": "Gradient ramp stop slides smoothly along falloff bar",
  "voronoi": "Cellular Voronoi walls flex subtly inside texture tile",
  "musgrave": "Multi-octave fractal terrain rises cleanly from baseline",
  "ambient-occlusion": "Contact shadow rings expand smoothly out of corner crease",
  "displacement": "Displaced height ridge lifts upward along surface normal",
  "transmission": "Refracted light ray shifts cleanly through glass slab",
  "subsurface": "Subsurface rays scatter cleanly beneath translucent surface",
  "clearcoat": "Glossy clearcoat layer lifts subtly above base substrate",
  "anisotropy": "Brushed specular streaks rotate cleanly inside disc",
  "material-preview": "LookDev sphere rotates slightly to reveal shaded side",
  "area-light": "Softbox rays extend downward in staggered cascade",
  "spot-light": "Lamp and cone aim cleanly while floor pool tracks the beam",
  "hdri-dome": "Environment sun core rises inside dome toward zenith",
  "render-region": "Crop brackets lock inward while inner tile frames up",
  "denoiser": "Firefly noise dots contract behind diagonal wipe",
  "point-light": "Omnidirectional point bulb pulses outward inside falloff halo",
  "sun-light": "Parallel directional sunbeams project diagonally forward",
  "ies-light": "Photometric web lobe expands smoothly beneath fixture",
  "portal-light": "Sky light arrow streams through portal aperture",
  "light-group": "Linked light emitters pulse in unison over group bus",
  "volume-scatter": "Volumetric scattering particles drift gently inside bounding box",
  "fog-atmosphere": "Atmospheric mist layers drift horizontally in staggered parallax",
  "caustics": "Refracted caustic beams converge sharply onto focal hot spot",
  "motion-blur": "Subject trails forward with staggered shutter streak lines",
  "depth-pass": "Depth slices separate vertically along Z-camera axis",
  "normal-pass": "Surface normal arrow extends perpendicularly off polygon face",
  "cryptomatte": "Isolated object ID matte pops cleanly from segmented pass",
  "render-samples": "Center Monte-Carlo sample tightens as surrounding grid converges",
  "adaptive-sampling": "Dense sample cluster focuses tightly on noisy region",
  "denoise-quality": "AI denoise quality sparkle rotates cleanly beside wipe frame",
  "render-settings": "Quality slider glides beneath active render frame",
  "output-image": "Export arrow exits cleanly through bottom gate of image frame",
  "rendered-view": "Lit studio sphere rotates subtly beneath specular highlight arc",
  "render-queue": "Batch queue playhead advances cleanly rightward",
  "aperture": "Iris blades rotate 24\u00b0 welded to barrel while center hole stops down",
  "depth-of-field": "Focal plane racks right while bokeh circles soften",
  "camera": "Camera frustum hood nudges subtly forward",
  "ortho-persp": "Perspective grid shifts cleanly toward orthographic projection",
  "camera-view": "Viewfinder reticle locks inward around active camera lens",
  "focal-length": "Field-of-view frustum narrows cleanly over millimeter span",
  "focus-distance": "Focal distance plane slides cleanly along range bar",
  "sensor-size": "Inner crop sensor expands toward full-frame gate",
  "safe-frame": "Inner safe-title guide locks crisply inside broadcast gate",
  "comp-guides": "Rule-of-thirds focal point locks cleanly on power intersection",
  "camera-track": "Solved 3D match-move trajectory locks across tracked features",
  "ortho-views": "Active orthographic quad indicator highlights cleanly",
  "local-view": "Focused object lifts cleanly inside local viewport ring",
  "isolate": "Solo brackets snap inward around isolated object",
  "xray-mode": "Occluded back volume reveals cleanly behind front surface",
  "overlays": "Overlay HUD layer shifts cleanly over viewport canvas",
  "orbit-view": "Turntable orbit arrow sweeps smoothly right around 3D object",
  "pan-hand": "Viewport pan hand glides smoothly right across canvas",
  "frame-selected": "Selected object expands smoothly to fill viewport frame",
  "split-viewport": "Opposing pane arrows expand cleanly outward from divider",
  "keyframe": "Keyframe diamond scales crisply on timeline axis",
  "graph-editor": "Bezier tangent handle pulls upward along ease-out slope",
  "timeline": "Timeline playhead glides right across clip lanes",
  "dope-sheet": "Staggered keyframe diamonds nudge smoothly right along tracks",
  "armature": "Octahedral bone rotates slightly around root joint",
  "pose-mode": "Articulated character rig shifts cleanly into active pose stance",
  "rig-ik": "IK goal effector arrow drives end joint downward",
  "rig-fk": "FK bone chain pivots forward from driven root joint",
  "pole-target": "Pole target locator pulls elbow direction cleanly rightward",
  "constraint": "Constrained chain links pull taut along shared axis",
  "driver": "Driven expression bolt pulses crisply on evaluation",
  "shape-key": "Morph targets blend cleanly across transition arcs",
  "nla-tracks": "Non-linear action strips slide smoothly in staggered sequence",
  "bake-anim": "Bake arrow stamps dense frame keys onto timeline",
  "pose-library": "Saved pose asset lifts subtly inside library card",
  "mirror-pose": "Symmetric limbs reflect cleanly across center rig axis",
  "particles": "Emitted particles disperse diagonally with 30ms stagger",
  "track-matte": "Lower matte tucks behind top track as alpha aperture opens",
  "onion-skin": "Ghost echo frames trail left in staggered onion-skin fan",
  "rigid-body": "Rigid block bounces cleanly off collision floor",
  "cloth": "Draped cloth pleats sway gently across hanging folds",
  "fluid": "Fluid droplet settles smoothly toward rippling liquid surface",
  "smoke-fire": "Buoyant flame plume rises smoothly from thermal core",
  "force-field": "Force vortex rings swirl smoothly around emitter core",
  "collision": "Impact trajectory ricochets upward off collider plane",
  "sim-cache": "Cached disk layers stack cleanly into memory store",
  "bake-sim": "Simulation data bakes cleanly down onto cache platter",
  "glare": "Optical bloom streak star rotates 15\u00b0 around specular flare",
  "defocus": "Circle-of-confusion blur ring softens outward cleanly",
  "vector-blur": "Velocity vector lines streak forward in staggered cascade",
  "chroma-key": "Keyed subject silhouette separates cleanly from screen backdrop",
  "vfx-tracker": "Search-region box locks crisply around tracked feature dot",
  "stabilize": "Stabilized frame counter-rotates smoothly back to level horizon",
  "roto": "Closed rotoscope control points expand smoothly around matte",
  "premultiply": "Premultiplied foreground alpha locks crisply inside RGB plate",
  "alpha-over": "Foreground plate settles cleanly over background layer",
  "curves-tone": "Control point glides upward along the S-curve tangent",
  "color-wheels": "Three-way grading wheels separate slightly from triad center",
  "razor-blade": "Clip halves split apart cleanly across the razor cut",
  "ripple-trim": "Edit bar and ripple arrow glide right along the track",
  "playhead": "CTI playhead and needle scrub smoothly right",
  "waveform": "Five audio meter bars flex vertically around center line",
  "transition": "Cross-fade diagonals widen smoothly across edit splice",
  "speed-remap": "Speedometer dial sweeps clockwise into high-speed ramp",
  "nest-clip": "Nested sub-clips tuck cleanly inside compound container",
  "nle-slip": "Media content slips smoothly between locked edit bounds",
  "nle-slide": "Clip slides horizontally between neighboring timeline cuts",
  "roll-edit": "Shared cut point rolls cleanly right between adjacent clips",
  "nle-lift": "Selected clip lifts cleanly upward leaving timeline gap",
  "nle-extract": "Extracted clip exits upward as surrounding clips close gap",
  "nle-overwrite": "Incoming clip drops directly down to overwrite track span",
  "nle-insert": "Insert arrow wedges downward as existing clips ripple apart",
  "multicam": "Active camera angle locks crisply in multicam bank",
  "video-scopes": "Vectorscope chroma trace sweeps cleanly across graticule",
  "media-proxy": "Lightweight proxy stream swaps cleanly beside source plate",
  "conform": "Conform verification tick settles cleanly inside media frame",
  "play": "Play triangle advances cleanly forward along transport",
  "pause": "Pause bars tighten cleanly inward to hold playback",
  "loop-playback": "Loop cycle rails glide forward and back in continuous motion",
  "timeline-marker": "Cue marker drops cleanly downward from timeline ruler",
  "pen-tool": "Technical drafting nib tilts crisply along its drawing axis",
  "boolean-union": "Merged union expands slightly as weld bridge tightens",
  "boolean-subtract": "Cutting volume presses cleanly inward into base shape",
  "frame-artboard": "Floating artboard label slides cleanly above the canvas frame",
  "auto-layout": "Flex blocks breathe apart as spacing constraint rail expands",
  "component": "Plug-in module tile detaches cleanly along 45\u00b0 snap axis",
  "mask-clip": "Clipped outer contour separates cleanly past the viewport edge",
  "snap-grid": "Snap target locks into magnet poles with subtle magnetic pull",
  "histogram": "Exposure bars flex vertically from the baseline",
  "eyedropper": "Sampler dips down-left toward the target pixel",
  "lasso-select": "Freehand lasso loop cinches subtly around its knot",
  "magic-wand": "Auto-select star rotates 45\u00b0 as smart region activates",
  "clone-stamp": "Sample transfer pulses cleanly into target ring",
  "healing-patch": "Healing patch settles smoothly onto retouched spot",
  "pathfinder": "Overlapping intersection core locks crisply between shapes",
  "offset-path": "Offset contour brackets expand evenly outward from source path",
  "simplify-path": "Redundant curve knots relax into a single smooth span",
  "join-paths": "Opposing path endpoints weld cleanly into shared vertex",
  "text-type": "Typographic stem scales crisply upward from baseline",
  "layout-constraints": "Pinning struts tether inner element tightly to parent bounds",
  "variants": "Active component state shifts subtly inside variant container",
  "prototype": "Interaction noodle guides flow cleanly into destination frame",
  "group": "Corner group bounds lock inward around nested children",
  "ungroup": "Released items separate diagonally out of group frame",
  "undo": "Undo arrow pulls crisply left along history loop",
  "redo": "Redo arrow advances crisply right along history loop",
  "save": "Disk shutter snaps cleanly into saved state",
  "export": "Export arrow lifts cleanly upward out of file tray",
  "import": "Import arrow drops cleanly down into project tray",
  "duplicate": "Duplicated layer offsets cleanly down-right from source",
  "delete": "Lid tilts cleanly open above trash container",
  "visibility": "Eye pupil dilates smoothly inside viewport iris",
  "lock": "Lock shackle settles firmly downward into body",
  "search": "Search loupe nudges subtly forward on focus",
  "filter": "Filter funnel contracts gently as query narrows",
  "sort": "Ascending and descending sort rails glide in opposition",
  "preferences": "Hexagonal hardware nut turns cleanly 30\u00b0",
  "hotkeys": "Keycap row depresses crisply inside keyboard frame",
  "measure": "Dimension caliper endpoints stretch outward along diagonal span",
  "annotate": "Freehand annotation tip sweeps upward along markup stroke",
  "bookmark": "Bookmark ribbon dips smoothly downward into slot",
  "collection": "Nested scene items settle neatly inside collection container",
  "outliner": "Child hierarchy branches indent cleanly right in staggered sequence",
  "properties": "Three inspector sliders glide smoothly to new parameter values",
  "modifier-stack": "Procedural modifier stack evaluates cleanly downward along pipeline",
  "multires": "Higher subdivision level scales crisply inside multires cage",
  "apply": "Commit checkmark scales crisply inside open apply frame",
  "clear": "Reset cross rotates gently 15\u00b0 on clear trigger",
  "sculta": "CSG sphere slides diagonally into cube for boolean union",
  "hullyeah": "Outer hull wraps taut while interior cloud points breathe",
  "bonedry": "Upper IK arm, wrist joint, and effector pivot around elbow joint",
  "jolteon": "Reflected light ray lifts cleanly off the surface plane",
  "rootcause": "Procedural flora branches grow upward from root ground",
  "clipen": "Bezier control handles extend outward smoothly from center anchor",
  "planner": "Output DAG node advances right with wire extending cleanly",
  "solid": "Isometric solid cube floats subtly upward",
  "wireframe": "Wireframe cube tilts gently with all vertices welded",
  "splat": "Three Gaussian splat quads breathe radially from center",
  "sdf": "Concentric signed-distance field contours expand radially",
  "soft-body": "Deformable cloth mesh flexes gently with soft shear"
};

const ROUNDED_PATHS: Record<StudioIconName, string> = {
  "extrude": "<g data-part=\"prism\"><path d=\"m4 17 8 4 8-4\" /><path d=\"M4 10v7\" /><path d=\"M20 10v7\" /><path d=\"M12 14v7\" /><path d=\"m4 10 8 4 8-4-8-4Z\" /></g><g data-part=\"stem\"><path d=\"M12 6V3\" /></g>",
  "bevel": "<path d=\"M4 18V6a2 2 0 0 1 2-2h6l8 8v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z\" /><g data-part=\"tick\"><path d=\"M17.5 4H20v2.5\" /></g>",
  "loft": "<g data-part=\"body\"><ellipse cx=\"12\" cy=\"5.5\" rx=\"6\" ry=\"2.25\" /><path d=\"M7.75 12a4.25 1.75 0 0 0 8.5 0\" /><path d=\"M4.5 18.5a7.5 2.5 0 0 0 15 0\" /><path d=\"M6 5.5c1.75 3.5 1.75 9.5-1.5 13\" /><path d=\"M18 5.5c-1.75 3.5-1.75 9.5 1.5 13\" /></g>",
  "revolve": "<path d=\"M12 3.5v12.5\"  /><g data-part=\"wing\"><path d=\"M12 5.5c4.25 0 6.5 1.85 6.5 4.5s-2.25 4.5-6.5 4.5\" /></g><g data-part=\"arc\"><path d=\"M6 16.5a6.5 3 0 0 0 12 0\"  /></g><path d=\"M7.5 6.75C6 7.6 5.5 8.7 5.5 10s.5 2.4 2 3.25\" />",
  "subdivide": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M12 4v16\" /><path d=\"M4 12h16\" /><g data-part=\"sub\"><path d=\"M16 4v8\" /><path d=\"M12 8h8\" /></g>",
  "loop-cut": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"15\" rx=\"2\" /><path d=\"M4 12h16\" /><g data-part=\"cut\"><path d=\"M12 3v18\"  /><circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "mirror": "<path d=\"M12 3v3\" /><path d=\"M12 10.5v3\" /><path d=\"M12 18v3\" /><path d=\"M6.5 5.5H7.75v13H3.5v-2Z\" fill=\"currentColor\" /><g data-part=\"clone\"><path d=\"M17.5 5.5H16.25v13H20.5v-2Z\" /></g>",
  "cloner": "<rect x=\"4\" y=\"5\" width=\"6.5\" height=\"14\" rx=\"1.5\" /><g data-part=\"c1\"><path d=\"M15 6.5v11\" /></g><g data-part=\"c2\"><path d=\"M20 8.5v7\" /></g><circle cx=\"7.25\" cy=\"12\" r=\"1.15\" fill=\"currentColor\" stroke=\"none\" />",
  "sweep": "<path d=\"M3.75 18A14.25 14.25 0 0 1 18 3.75\" /><circle cx=\"6\" cy=\"18\" r=\"2.25\" /><g data-part=\"tip\"><circle cx=\"18\" cy=\"6\" r=\"2.25\" /></g><path d=\"M8.25 18A9.75 9.75 0 0 1 18 8.25\" />",
  "shell": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"inner\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" rx=\"1\" /></g><path d=\"M4 12h4.5\" />",
  "sketch": "<g data-part=\"plane\"><path d=\"M13.75 4.5 19.25 10l-8.5 8.5-4.75 1 1-4.75Z\" /><path d=\"m11.5 6.75 5.5 5.5\" /></g><path d=\"M4 19.5h16\" />",
  "spin-screw": "<path d=\"M12 3v18\" /><g data-part=\"t1\"><path d=\"M6.5 6.5c3-2 8-2 11 0\" /></g><g data-part=\"t2\"><path d=\"M6.5 12c3-2 8-2 11 0\" /></g><g data-part=\"t3\"><path d=\"M6.5 17.5c3-2 8-2 11 0\" /></g>",
  "array-grid": "<rect x=\"4\" y=\"4\" width=\"6\" height=\"6\" rx=\"1.25\" /><g data-part=\"c1\"><rect x=\"14\" y=\"4\" width=\"6\" height=\"6\" rx=\"1.25\" /></g><g data-part=\"c2\"><rect x=\"4\" y=\"14\" width=\"6\" height=\"6\" rx=\"1.25\" /></g><g data-part=\"c3\"><rect x=\"14\" y=\"14\" width=\"6\" height=\"6\" rx=\"1.25\" /></g>",
  "lattice": "<g data-part=\"cage\"><path d=\"M4 6.5c4-3.25 12 3.25 16 0\" /><path d=\"M4 12c4-3.25 12 3.25 16 0\" /><path d=\"M4 17.5c4-3.25 12 3.25 16 0\" /><path d=\"M4 6.5c1.25 3.5-1.25 7.5 0 11\" /><path d=\"M12 6.5c1.25 3.5-1.25 7.5 0 11\" /><path d=\"M20 6.5c1.25 3.5-1.25 7.5 0 11\" /></g>",
  "solidify": "<g data-part=\"top\"><path d=\"M4 9.5 12 5l8 4.5-8 4.5Z\" /></g><path d=\"M4 9.5v5L12 19l8-4.5v-5\" /><path d=\"M12 14v5\" />",
  "shrinkwrap": "<path d=\"M4 19a8 6 0 0 1 16 0\" /><path d=\"M5 5h14\" /><g data-part=\"proj\"><path d=\"M12 5v5.5\" /><path d=\"m9.5 8.25 2.5 2.5 2.5-2.5\" /></g>",
  "knife": "<g data-part=\"blade\"><path d=\"M4.5 19.5 19.5 4.5\" /><path d=\"M4.5 13.5 13.5 4.5H19.5V10.5L10.5 19.5\" /></g><circle cx=\"4.5\" cy=\"19.5\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" />",
  "knife-project": "<g data-part=\"proj\"><rect x=\"8\" y=\"4\" width=\"8\" height=\"4.5\" rx=\"1.25\" /><path d=\"M9 8.5v4.5\" /><path d=\"M15 8.5v4.5\" /></g><path d=\"M4 19.5 7.5 13h9l3.5 6.5Z\" /><path d=\"M9.5 16.25h5\" />",
  "inset": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"inner\"><rect x=\"9\" y=\"9\" width=\"6\" height=\"6\" rx=\"1\" /></g><path d=\"m5.25 5.25 1.5 1.5\" /><path d=\"m18.75 5.25-1.5 1.5\" /><path d=\"m5.25 18.75 1.5-1.5\" /><path d=\"m18.75 18.75-1.5-1.5\" />",
  "bridge": "<rect x=\"3.5\" y=\"5\" width=\"4.5\" height=\"14\" rx=\"1.25\" /><rect x=\"16\" y=\"5\" width=\"4.5\" height=\"14\" rx=\"1.25\" /><g data-part=\"rails\"><path d=\"M8 9h8\" /><path d=\"M8 15h8\" /></g>",
  "merge-weld": "<g data-part=\"v1\"><path d=\"M5.5 6.5 10.75 10.5\" /><circle cx=\"5\" cy=\"6\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"v2\"><path d=\"M5.5 17.5 10.75 13.5\" /><circle cx=\"5\" cy=\"18\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M16 12h4\" /><g data-part=\"core\"><circle cx=\"13\" cy=\"12\" r=\"3.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "weld-distance": "<path d=\"M8.5 5.25a7.5 7.5 0 0 1 7 0M18.75 8.5a7.5 7.5 0 0 1 0 7M15.5 18.75a7.5 7.5 0 0 1-7 0M5.25 15.5a7.5 7.5 0 0 1 0-7\" /><g data-part=\"l\"><circle cx=\"9.25\" cy=\"12\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"r\"><circle cx=\"14.75\" cy=\"12\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "smooth": "<g data-part=\"curve\"><path d=\"M4.5 18.5C4.5 10 10 5.5 19.5 5.5\" /></g><path d=\"M4.5 10.5V5.5h5\" /><path d=\"M4.5 18.5h15\" /><circle cx=\"19.5\" cy=\"5.5\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" />",
  "decimate": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M12 4v16\" /><g data-part=\"tris\"><path d=\"M4 12h8\" /><path d=\"m4.75 4.75 7.25 7.25\" /><path d=\"m4.75 19.25 7.25-7.25\" /></g>",
  "fill-cap": "<path d=\"M4 12.5v3.5L12 20l8-4v-3.5\" /><path d=\"M12 16v4\" /><g data-part=\"cap\"><path d=\"M4.5 8 12 4.25 19.5 8 12 11.75Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "edge-slide": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"edge\"><path d=\"M10.5 4v16\" /><path d=\"m14 9.5 2.5 2.5-2.5 2.5\" /></g>",
  "vertex-slide": "<path d=\"M4 17.5 12 6.5 20 17.5\" /><path d=\"M4 17.5h16\" /><g data-part=\"vtx\"><circle cx=\"12\" cy=\"6.5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><path d=\"m16.5 5 2 2-2 2\" /></g>",
  "rip-edge": "<g data-part=\"l\"><path d=\"M4 6a1.5 1.5 0 0 1 1.5-1.5H10L8 19.5H5.5A1.5 1.5 0 0 1 4 18Z\" /></g><g data-part=\"r\"><path d=\"M20 6a1.5 1.5 0 0 0-1.5-1.5H14l2 15h2.5A1.5 1.5 0 0 0 20 18Z\" /></g>",
  "dissolve": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"seam\"><path d=\"M12 7v2\" /><path d=\"M12 11.5v1\" /><path d=\"M12 15v2\" /></g>",
  "split-mesh": "<g data-part=\"l\"><rect x=\"3.5\" y=\"5\" width=\"6.5\" height=\"14\" rx=\"1.5\" /></g><g data-part=\"r\"><rect x=\"14\" y=\"5\" width=\"6.5\" height=\"14\" rx=\"1.5\" /></g>",
  "separate": "<path d=\"M4 10.5V18a2 2 0 0 0 2 2h7.5a2 2 0 0 0 2-2v-3.5\" /><g data-part=\"part\"><rect x=\"11.5\" y=\"4\" width=\"8.5\" height=\"8.5\" rx=\"1.5\" /><path d=\"m14 10 3.5-3.5\" /></g>",
  "join-mesh": "<g data-part=\"a\"><rect x=\"4\" y=\"10.5\" width=\"9.5\" height=\"9.5\" rx=\"1.5\" /></g><g data-part=\"b\"><rect x=\"10.5\" y=\"4\" width=\"9.5\" height=\"9.5\" rx=\"1.5\" /></g><circle cx=\"12\" cy=\"12\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" />",
  "pivot-origin": "<g data-part=\"arms\"><path d=\"M12 2.75v4.75\" /><path d=\"M12 16.5v4.75\" /><path d=\"M2.75 12h4.75\" /><path d=\"M16.5 12h4.75\" /></g><g data-part=\"core\"><circle cx=\"12\" cy=\"12\" r=\"4.25\"  /><circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "move": "<g data-part=\"gizmo\"><path d=\"M12 3.5v17\" /><path d=\"M3.5 12h17\" /><path d=\"m9.5 6 2.5-2.5L14.5 6\" /><path d=\"m9.5 18 2.5 2.5 2.5-2.5\" /><path d=\"M6 9.5 3.5 12 6 14.5\" /><path d=\"M18 9.5 20.5 12 18 14.5\" /></g>",
  "rotate": "<g data-part=\"arc\"><path d=\"M19.5 12a7.5 7.5 0 1 1-2.2-5.3\" /><path d=\"M17.5 3.5v3.75h-3.75\" /></g><circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" />",
  "scale": "<rect x=\"4\" y=\"12.5\" width=\"7.5\" height=\"7.5\" rx=\"1.5\" /><g data-part=\"arrow\"><path d=\"M14 4h6v6\" /><path d=\"m11.5 12.5 8.25-8.25\" /></g>",
  "gizmo-toggle": "<g data-part=\"triad\"><path d=\"M12 5.25v8.25\" /><path d=\"m12 13.5 7 4\" /><path d=\"m12 13.5-7 4\" /><circle cx=\"12\" cy=\"5.25\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19\" cy=\"17.5\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"5\" cy=\"17.5\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-vertex": "<rect x=\"5\" y=\"5\" width=\"14\" height=\"14\" rx=\"1.5\" /><g data-part=\"verts\"><circle cx=\"5\" cy=\"5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19\" cy=\"5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"5\" cy=\"19\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19\" cy=\"19\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-edge": "<path d=\"M5 10V18a1.5 1.5 0 0 0 1.5 1.5h11A1.5 1.5 0 0 0 19 18v-8\" /><g data-part=\"edge\"><path d=\"M4.5 5.5h15\" /><circle cx=\"4.5\" cy=\"5.5\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19.5\" cy=\"5.5\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-face": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"face\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" rx=\"1\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-box": "<g data-part=\"box\"><path d=\"M4 8V6a2 2 0 0 1 2-2h2\" /><path d=\"M16 4h2a2 2 0 0 1 2 2v2\" /><path d=\"M20 16v2a2 2 0 0 1-2 2h-2\" /><path d=\"M8 20H6a2 2 0 0 1-2-2v-2\" /><path d=\"M11 4h2\" /><path d=\"M11 20h2\" /><path d=\"M4 11v2\" /><path d=\"M20 11v2\" /></g>",
  "select-circle": "<g data-part=\"ring\"><path d=\"M8.5 4.75a8 8 0 0 1 7 0M19.25 8.5a8 8 0 0 1 0 7M15.5 19.25a8 8 0 0 1-7 0M4.75 15.5a8 8 0 0 1 0-7\" /></g><circle cx=\"12\" cy=\"12\" r=\"2\" fill=\"currentColor\" stroke=\"none\" />",
  "align-objects": "<path d=\"M4.5 3.5v17\" /><g data-part=\"b1\"><rect x=\"8.5\" y=\"5.5\" width=\"11.5\" height=\"4.5\" rx=\"1.25\" /></g><g data-part=\"b2\"><rect x=\"8.5\" y=\"14\" width=\"7.5\" height=\"4.5\" rx=\"1.25\" /></g>",
  "distribute": "<g data-part=\"l\"><path d=\"M4 4v16\" /></g><g data-part=\"r\"><path d=\"M20 4v16\" /></g><rect x=\"9.25\" y=\"6.5\" width=\"5.5\" height=\"11\" rx=\"1.25\" />",
  "proportional-edit": "<g data-part=\"curve\"><path d=\"M4.5 18.25C8 18.25 8.75 7.25 12 7.25S16 18.25 19.5 18.25\" /></g><g data-part=\"apex\"><circle cx=\"12\" cy=\"7.25\" r=\"2.65\" fill=\"currentColor\" stroke=\"none\" /></g><circle cx=\"4.5\" cy=\"18.25\" r=\"1.6\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19.5\" cy=\"18.25\" r=\"1.6\" fill=\"currentColor\" stroke=\"none\" />",
  "magnet-snap": "<g data-part=\"mag\"><path d=\"M4 5.5v7a8 8 0 0 0 16 0v-7h-4.25v7a3.75 3.75 0 0 1-7.5 0v-7Z\" /><path d=\"M4 9.5h4.25\" /><path d=\"M15.75 9.5H20\" /></g>",
  "invert-select": "<path d=\"M3.5 7V5.25A1.75 1.75 0 0 1 5.25 3.5H7M17 3.5h1.75a1.75 1.75 0 0 1 1.75 1.75V7M20.5 17v1.75a1.75 1.75 0 0 1-1.75 1.75H17M7 20.5H5.25a1.75 1.75 0 0 1-1.75-1.75V17\" /><g data-part=\"core\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" rx=\"1.25\" /><path d=\"M16 8v8H8Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "flip-normals": "<path d=\"M4 12h16\" /><g data-part=\"up\"><path d=\"M12 9V4\" /><path d=\"m9 6.75 3-3 3 3\" /></g><g data-part=\"dn\"><path d=\"M12 15v5\" /><path d=\"m9 17.25 3 3 3-3\" /></g>",
  "sculpt": "<g data-part=\"clay\"><path d=\"M3.5 19.5c2.75 0 3.25-5 7.25-5s4.25 5 9.75 5H3.5Z\" /></g><g data-part=\"brush\"><path d=\"M20 4 13 9.25\"  /><circle cx=\"10.75\" cy=\"10.5\" r=\"2.15\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "weight-paint": "<circle cx=\"12\" cy=\"12\" r=\"8.5\" /><g data-part=\"mid\"><circle cx=\"12\" cy=\"12\" r=\"5\" /></g><g data-part=\"core\"><circle cx=\"12\" cy=\"12\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "sculpt-draw": "<path d=\"M3.5 16.5c3-5.25 5.75-5.25 8.5-5.25s5.5 0 8.5 5.25\" /><path d=\"M3.5 19.5h17\" /><g data-part=\"arrow\"><path d=\"M12 4v5.25\" /><path d=\"m9.5 6.5 2.5-2.5L14.5 6.5\" /></g>",
  "sculpt-grab": "<path d=\"M4 16.5c3.5 0 4.5-6.5 9-6.5 2 0 3.75 1.75 5.5 4\" /><g data-part=\"pull\"><path d=\"m14.5 8.5 5-4\" /><path d=\"M15.5 4.5h4v4\" /></g><path d=\"M4 19.5h16\" />",
  "sculpt-smooth": "<g data-part=\"wave\"><path d=\"M4 8.5C6 10.5 7.5 10.25 9.25 8c1.5-2.25 4-2.25 5.5 0 1.75 2.25 3.25 2.5 5.25.5\" /></g><path d=\"M4 19h16\" /><path d=\"M12 10.75v5\" /><path d=\"m9.5 13.5 2.5 2.5 2.5-2.5\" />",
  "sculpt-inflate": "<g data-part=\"orb\"><circle cx=\"12\" cy=\"12\" r=\"5\" /></g><path d=\"M12 3.5v2\" /><path d=\"M12 18.5v2\" /><path d=\"M3.5 12h2\" /><path d=\"M18.5 12h2\" />",
  "sculpt-pinch": "<g data-part=\"l\"><path d=\"M4 5.5c4 1 6 3.5 6 6.5s-2 5.5-6 6.5\" /></g><g data-part=\"r\"><path d=\"M20 5.5c-4 1-6 3.5-6 6.5s2 5.5 6 6.5\" /></g><path d=\"M12 4.5v15\" />",
  "sculpt-flatten": "<g data-part=\"plane\"><path d=\"M4 11.5h16\" /><path d=\"M12 4.5v4.5\" /><path d=\"m9.5 7 2.5 2.5L14.5 7\" /></g><path d=\"M5 18.5c2-3 4.5-4 7-4s5 1 7 4\" />",
  "clay-strips": "<g data-part=\"s1\"><rect x=\"4\" y=\"4.5\" width=\"12.5\" height=\"4.5\" rx=\"1.5\" /></g><g data-part=\"s2\"><path d=\"M4.5 12h15\" /></g><g data-part=\"s3\"><rect x=\"7.5\" y=\"15\" width=\"12.5\" height=\"4.5\" rx=\"1.5\" /></g>",
  "sculpt-mask": "<circle cx=\"12\" cy=\"12\" r=\"8\" /><g data-part=\"mask\"><path d=\"m6.5 17.5 11-11\" /><path d=\"m10.25 19.5 9.25-9.25\" /></g>",
  "dyntopo": "<path d=\"M3.5 19 12 4.5 20.5 19Z\" /><g data-part=\"sub\"><path d=\"M7.75 11.75h8.5\" /><path d=\"M7.75 11.75 12 19l4.25-7.25\" /></g><path d=\"M12 11.75V19\" />",
  "voxel-remesh": "<path d=\"M4 6a2 2 0 0 1 2-2h6v8h8v6a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z\" /><path d=\"M12 12v8\" /><path d=\"M4 12h8\" /><g data-part=\"vox\"><rect x=\"15.25\" y=\"4\" width=\"4.75\" height=\"4.75\" rx=\"1\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "uv-unwrap": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M12 4v16\" /><path d=\"M4 12h16\" /><g data-part=\"tile1\"><rect x=\"6.25\" y=\"6.25\" width=\"3.5\" height=\"3.5\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"tile2\"><rect x=\"14.25\" y=\"14.25\" width=\"3.5\" height=\"3.5\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "normal-map": "<path d=\"M9.25 13.8 3.5 16.5 12 20.5 20.5 16.5 14.75 13.8\" /><g data-part=\"vec\"><path d=\"M12 16V4\"  /><path d=\"m8.5 7.5 3.5-3.5 3.5 3.5\"  /></g>",
  "noise-map": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"w1\"><path d=\"M4 9.75c2.25-1.75 4.25 1.75 6.75 0s4.25 1.75 9.25 0\" /></g><g data-part=\"w2\"><path d=\"M4 14.75c2.25-1.75 4.25 1.75 6.75 0s4.25 1.75 9.25 0\"  /></g>",
  "bake-texture": "<g data-part=\"mesh\"><path d=\"M12 3 17.5 6.25v4.5L12 14 6.5 10.75v-4.5Z\" /><path d=\"M6.5 6.25 12 9.5l5.5-3.25\" /></g><path d=\"M4 17.5 12 21l8-3.5\"  /><g data-part=\"rays\"><path d=\"M7.5 14.5v1.5\"  /><path d=\"M16.5 14.5v1.5\"  /></g>",
  "pack-islands": "<path d=\"M4 7.5V5.5A1.5 1.5 0 0 1 5.5 4h2\" /><path d=\"M16.5 4h2A1.5 1.5 0 0 1 20 5.5v2\" /><path d=\"M20 16.5v2a1.5 1.5 0 0 1-1.5 1.5h-2\" /><path d=\"M7.5 20h-2A1.5 1.5 0 0 1 4 18.5v-2\" /><rect x=\"6.5\" y=\"7\" width=\"4.5\" height=\"10\" rx=\"1\" /><g data-part=\"a\"><rect x=\"13.25\" y=\"7\" width=\"4.25\" height=\"5\" rx=\"0.75\" /></g><g data-part=\"b\"><rect x=\"13.25\" y=\"14.25\" width=\"4.25\" height=\"2.75\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "average-islands": "<g data-part=\"l\"><rect x=\"4\" y=\"8\" width=\"6.5\" height=\"8\" rx=\"1.25\" /></g><g data-part=\"r\"><rect x=\"13.5\" y=\"8\" width=\"6.5\" height=\"8\" rx=\"1.25\" /></g><path d=\"M9 4.5h6\" /><path d=\"M9 19.5h6\" />",
  "uv-seam": "<path d=\"M9 6H5.5A1.5 1.5 0 0 0 4 7.5v9A1.5 1.5 0 0 0 5.5 18H9\" /><path d=\"M15 6h3.5A1.5 1.5 0 0 1 20 7.5v9a1.5 1.5 0 0 1-1.5 1.5H15\" /><g data-part=\"seam\"><path d=\"M12 4v3\" /><path d=\"M12 10.5v3\" /><path d=\"M12 17v3\" /></g>",
  "uv-pin": "<g data-part=\"pin\"><path d=\"m13.75 5.25 5 5-3.5 3.5-5-5Z\" /><path d=\"m8.75 7.25 8 8\" /><path d=\"m12.75 11.25-7.5 7.5\" /></g>",
  "uv-relax": "<g data-part=\"grid\"><path d=\"M5 5.5c4.5 1 9.5-1 14 0-1 4.5 1 9.5 0 13-4.5-1-9.5 1-14 0 1-4.5-1-9.5 0-13Z\" /><path d=\"M5 12h14\" /><path d=\"M12 5.5v13\" /></g>",
  "project-view": "<path d=\"M3.5 12S7 6.5 12 6.5 20.5 12 20.5 12 17 17.5 12 17.5 3.5 12 3.5 12Z\" /><g data-part=\"quad\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" rx=\"1\" /></g>",
  "smart-uv": "<path d=\"M10 4.5H6a2 2 0 0 0-2 2V18a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4\" /><path d=\"M4 12h10\" /><path d=\"M10 12v8\" /><g data-part=\"star\"><path d=\"M16.5 4v6\" /><path d=\"M13.5 7h6\" /></g>",
  "checker-map": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"a\"><rect x=\"5\" y=\"5\" width=\"7\" height=\"7\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"b\"><rect x=\"12\" y=\"12\" width=\"7\" height=\"7\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "shader-node": "<circle cx=\"12\" cy=\"12\" r=\"7\" /><g data-part=\"spec\"><path d=\"M9 10a3.5 3.5 0 0 1 3.5-3.5\" /></g><path d=\"M3 12h2\" /><path d=\"M19 12h2\" /><g data-part=\"orb\"><circle cx=\"14.5\" cy=\"14.5\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "base-color": "<g data-part=\"drop\"><path d=\"M12 3.75C9 8 6 11 6 14.25a6 6 0 0 0 12 0C18 11 15 8 12 3.75Z\" /><path d=\"M9.5 14.5a2.5 2.5 0 0 0 2.5 2.5\" /></g>",
  "roughness": "<path d=\"M4 18.5h16\" /><path d=\"m4 14.5 2.75-3 2.5 2.5 2.75-3.5 2.75 3.5 2.5-2.5 2.75 3\" /><g data-part=\"rays\"><path d=\"M12 4.5v3\" /><path d=\"m7.5 6 1.5 2\" /><path d=\"m16.5 6-1.5 2\" /></g>",
  "metalness": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"sheen\"><path d=\"M8.5 19.5 19.5 8.5\" /><path d=\"M4.5 15.5 15.5 4.5\" /></g>",
  "emission": "<circle cx=\"12\" cy=\"12\" r=\"3.25\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"rays\"><path d=\"M12 3.25v2.25\" /><path d=\"M12 18.5v2.25\" /><path d=\"M3.25 12h2.25\" /><path d=\"M18.5 12h2.25\" /><path d=\"m5.75 5.75 1.75 1.75\" /><path d=\"m16.5 16.5 1.75 1.75\" /><path d=\"m18.25 5.75-1.75 1.75\" /><path d=\"m7.5 16.5-1.75 1.75\" /></g>",
  "opacity": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"split\"><path d=\"M12 4v16\" /><rect x=\"14.25\" y=\"6.5\" width=\"3\" height=\"3\" rx=\"0.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"14.25\" y=\"14.5\" width=\"3\" height=\"3\" rx=\"0.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "node-mix": "<g data-part=\"a\"><circle cx=\"9.25\" cy=\"12\" r=\"5.25\" /></g><g data-part=\"b\"><circle cx=\"14.75\" cy=\"12\" r=\"5.25\" /></g>",
  "node-add": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"op\"><path d=\"M12 8.25v7.5\" /><path d=\"M8.25 12h7.5\" /></g>",
  "node-multiply": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"op\"><path d=\"m9 9 6 6\" /><path d=\"m15 9-6 6\" /></g>",
  "image-texture": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"m4.5 16.5 4.75-4.75 3.5 3.5 2.5-2.5 4.25 4.25\" /><g data-part=\"sun\"><circle cx=\"9\" cy=\"8.75\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "gradient": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"9.5\" rx=\"2\" /><rect x=\"4.5\" y=\"5\" width=\"5\" height=\"8.5\" rx=\"1.25\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"mid\"><path d=\"M13.5 4.5V14\" /></g><circle cx=\"6.5\" cy=\"18.25\" r=\"1.6\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"stop\"><circle cx=\"17.5\" cy=\"18.25\" r=\"1.6\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M8.5 18.25h7\" />",
  "voronoi": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"cells\"><path d=\"M11.5 4 9.5 11.5 4 13.5\" /><path d=\"M9.5 11.5 15 14.5 20 11\" /><path d=\"M15 14.5 13 20\" /></g>",
  "musgrave": "<g data-part=\"peaks\"><path d=\"M3.5 18.5 7 12l2.5 3.5L13 6l3 7.5 2-2.5 2.5 7.5\" /></g><path d=\"M3.5 18.5h17\" />",
  "ambient-occlusion": "<path d=\"M5 4v15h15\" /><g data-part=\"r1\"><path d=\"M5 13a6 6 0 0 1 6 6\" /></g><g data-part=\"r2\"><path d=\"M5 8.5a10.5 10.5 0 0 1 10.5 10.5\" /></g>",
  "displacement": "<path d=\"M3.5 18.5h17\" /><g data-part=\"ridge\"><path d=\"M3.5 15.5c4 0 4.5-6.5 8.5-6.5s4.5 6.5 8.5 6.5\" /></g><g data-part=\"vec\"><path d=\"M12 3.5v4\" /><path d=\"m9.5 5.5 2.5-2 2.5 2\" /></g>",
  "transmission": "<rect x=\"9\" y=\"4\" width=\"6\" height=\"16\" rx=\"1.5\" /><g data-part=\"ray\"><path d=\"M3.5 8.5 9 10.5\" /><path d=\"M9 10.5 15 13.5\" /><path d=\"M15 13.5 20.5 15.5\" /></g>",
  "subsurface": "<path d=\"M3.5 10h17\" /><path d=\"M5.5 4.5 10.5 10\" /><g data-part=\"glow\"><path d=\"M10.5 10 7 19\" /><path d=\"M10.5 10 13 19\" /><path d=\"M10.5 10 18 16.5\" /></g>",
  "clearcoat": "<path d=\"M4 18.5a8 8 0 0 1 16 0Z\" /><g data-part=\"coat\"><path d=\"M6.5 7.5a8.5 8.5 0 0 1 11 0\" /></g>",
  "anisotropy": "<circle cx=\"12\" cy=\"12\" r=\"8\" /><g data-part=\"bowtie\"><path d=\"m7.5 11.5 4-4\" /><path d=\"m7.25 16.75 9.5-9.5\" /><path d=\"m12.5 16.5 4-4\" /></g>",
  "material-preview": "<g data-part=\"sphere\"><circle cx=\"12\" cy=\"12\" r=\"8\" /><path d=\"M12 4v16\" /><path d=\"M12 9h7\" /><path d=\"M12 15h7\" /><circle cx=\"8.25\" cy=\"9.5\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "area-light": "<path d=\"M4 5.5h16l-2 5H6Z\" /><g data-part=\"l\"><path d=\"M7.5 14.5 6 19.5\"  /></g><g data-part=\"c\"><path d=\"M12 14.5v5.5\"  /></g><g data-part=\"r\"><path d=\"M16.5 14.5 18 19.5\"  /></g>",
  "spot-light": "<g data-part=\"beam\"><path d=\"m8.5 3.5 7 0-2 5h-3Z\" /><path d=\"M10 8.5 4.5 19.5\"  /><path d=\"M14 8.5 19.5 19.5\"  /></g><g data-part=\"pool\"><ellipse cx=\"12\" cy=\"19.5\" rx=\"7.5\" ry=\"1.5\" /></g>",
  "hdri-dome": "<path d=\"M3 18a9 9 0 0 1 18 0\" /><path d=\"M3 18h18\" /><g data-part=\"sun\"><circle cx=\"12\" cy=\"13.5\" r=\"2.1\"  /></g><g data-part=\"ray\"><path d=\"M12 4v2.25\" /></g>",
  "render-region": "<g data-part=\"frame\"><path d=\"M3.5 8V5.5a2 2 0 0 1 2-2H8\" /><path d=\"M16 3.5h2.5a2 2 0 0 1 2 2V8\" /><path d=\"M20.5 16v2.5a2 2 0 0 1-2 2H16\" /><path d=\"M8 20.5H5.5a2 2 0 0 1-2-2V16\" /></g><g data-part=\"tile\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" rx=\"1\"  /></g>",
  "denoiser": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M4.6 19.4 19.4 4.6\"  /><g data-part=\"d1\"><circle cx=\"8\" cy=\"8\" r=\"1.25\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"d2\"><circle cx=\"11.75\" cy=\"7.75\" r=\"1.25\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"d3\"><circle cx=\"7.75\" cy=\"11.75\" r=\"1.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "point-light": "<g data-part=\"bulb\"><circle cx=\"12\" cy=\"12\" r=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M9.5 6.25a6.25 6.25 0 0 1 5 0M17.75 9.5a6.25 6.25 0 0 1 0 5M14.5 17.75a6.25 6.25 0 0 1-5 0M6.25 14.5a6.25 6.25 0 0 1 0-5\" /><path d=\"M12 3v1.25\" /><path d=\"M12 19.75V21\" /><path d=\"M3 12h1.25\" /><path d=\"M19.75 12H21\" />",
  "sun-light": "<circle cx=\"8.5\" cy=\"8.5\" r=\"3.5\" /><g data-part=\"rays\"><path d=\"m14.5 9.5 5 5\" /><path d=\"m11.5 13 5 5\" /><path d=\"m8 15.5 4.5 4.5\" /></g>",
  "ies-light": "<path d=\"M7.5 4.5h9\" /><g data-part=\"lobe\"><path d=\"M12 4.5C7 9 6 15.5 12 20c6-4.5 5-11 0-15.5Z\" /><path d=\"M12 9v6\" /></g>",
  "portal-light": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"ray\"><path d=\"M4 12h11\" /><path d=\"m12 9 3 3-3 3\" /></g>",
  "light-group": "<g data-part=\"bulbs\"><circle cx=\"8\" cy=\"8.5\" r=\"3.25\" /><circle cx=\"16\" cy=\"8.5\" r=\"3.25\" /></g><path d=\"M4.5 18.5h15\" /><path d=\"M8 14.5v4\" /><path d=\"M16 14.5v4\" />",
  "volume-scatter": "<path d=\"M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2\" /><g data-part=\"p1\"><circle cx=\"8.75\" cy=\"9.25\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p2\"><circle cx=\"15.25\" cy=\"9.5\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p3\"><circle cx=\"12\" cy=\"14.75\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "fog-atmosphere": "<g data-part=\"l1\"><path d=\"M4 7.5c3-2 5 2 8 0s5 2 8 0\" /></g><g data-part=\"l2\"><path d=\"M4 12.5c3-2 5 2 8 0s5 2 8 0\" /></g><path d=\"M6 17.5h12\" />",
  "caustics": "<path d=\"M4 6c2.5-1.75 5.5-1.75 8 0s5.5 1.75 8 0\" /><path d=\"M6.5 9.5 12 18.5l5.5-9\" /><path d=\"M6.5 19h11\" /><g data-part=\"focus\"><circle cx=\"12\" cy=\"18.75\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "motion-blur": "<g data-part=\"obj\"><circle cx=\"16\" cy=\"12\" r=\"4.5\" /></g><g data-part=\"trails\"><path d=\"M4 8h4.5\" /><path d=\"M3 12h5.5\" /><path d=\"M4.5 16H8\" /></g>",
  "depth-pass": "<g data-part=\"near\"><path d=\"M5 7 12 4.25 19 7 12 9.75Z\" /></g><path d=\"M5 12 12 14.75 19 12\" /><g data-part=\"far\"><path d=\"M5 17 12 19.75 19 17\" /></g>",
  "normal-pass": "<path d=\"M4 15.5 12 11.5l8 4-8 4Z\" /><g data-part=\"axes\"><path d=\"M12 15.5V4\" /><path d=\"m9 7 3-3 3 3\" /></g>",
  "cryptomatte": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M4 12h16\" /><path d=\"M12 4v8\" /><path d=\"M9.5 12v8\" /><g data-part=\"id\"><rect x=\"13.5\" y=\"14\" width=\"4.5\" height=\"4\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "render-samples": "<circle cx=\"5.5\" cy=\"5.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"12\" cy=\"5.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"18.5\" cy=\"5.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"5.5\" cy=\"12\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"core\"><circle cx=\"12\" cy=\"12\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g><circle cx=\"18.5\" cy=\"12\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"5.5\" cy=\"18.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"12\" cy=\"18.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"18.5\" cy=\"18.5\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" />",
  "adaptive-sampling": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"cluster\"><circle cx=\"8\" cy=\"8.5\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"12.5\" cy=\"8.5\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"8\" cy=\"13\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" /></g><circle cx=\"16\" cy=\"16\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" />",
  "denoise-quality": "<path d=\"M10.5 4.5H6a2 2 0 0 0-2 2V18a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-4.5\" /><path d=\"M12 6.5V18\" /><circle cx=\"7.75\" cy=\"9.25\" r=\"1.2\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"8.75\" cy=\"13\" r=\"1.2\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"7.75\" cy=\"16.25\" r=\"1.2\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"star\"><path d=\"M17 4v5.5\" /><path d=\"M14.25 6.75h5.5\" /></g>",
  "render-settings": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"10\" rx=\"2\" /><g data-part=\"spark\"><path d=\"M12 7.5v4\" /><path d=\"M10 9.5h4\" /></g><path d=\"M4 18.5h16\" /><g data-part=\"knob\"><circle cx=\"14.5\" cy=\"18.5\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "output-image": "<path d=\"M7.5 16H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h12a2 2 0 0 1 2 2v8a2 2 0 0 1-2 2h-1.5\" /><g data-part=\"arrow\"><path d=\"M12 10.5V20\" /><path d=\"m9 17 3 3 3-3\" /></g><circle cx=\"8\" cy=\"8.25\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" />",
  "rendered-view": "<g data-part=\"orb\"><circle cx=\"12\" cy=\"12\" r=\"8\" /><path d=\"M12 4.75a7.25 7.25 0 0 0 0 14.5 4.25 7.25 0 0 1 0-14.5Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M13.5 7.25a4.75 4.75 0 0 1 3.25 3.25\" /></g>",
  "render-queue": "<path d=\"M3.5 6.5h13.5\" /><path d=\"M3.5 12h9\" /><path d=\"M3.5 17.5h13.5\" /><g data-part=\"play\"><path d=\"m15.5 9 5 3-5 3Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "aperture": "<circle cx=\"12\" cy=\"12\" r=\"8\" /><g data-part=\"hole\"><circle cx=\"12\" cy=\"12\" r=\"3.25\"  /></g><g data-part=\"blades\"><path d=\"M12 8.75h7.1\" /><path d=\"M15.25 12v7.1\" /><path d=\"M12 15.25H4.9\" /><path d=\"M8.75 12V4.9\" /></g>",
  "depth-of-field": "<g data-part=\"bokeh\"><circle cx=\"5.25\" cy=\"12\" r=\"2.35\" /><circle cx=\"18.75\" cy=\"12\" r=\"2.35\" /></g><g data-part=\"plane\"><path d=\"M12 3.5v17\" /><circle cx=\"12\" cy=\"12\" r=\"2.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "camera": "<rect x=\"3.5\" y=\"6.5\" width=\"12\" height=\"11\" rx=\"2\" /><g data-part=\"lens\"><path d=\"m15.5 10 5-2.5v9l-5-2.5\" /></g>",
  "ortho-persp": "<g data-part=\"grid\"><path d=\"M4 5.5h16L17 18.5H7Z\" /><path d=\"M12 5.5v13\" /><path d=\"M5.5 12h13\" /></g>",
  "camera-view": "<g data-part=\"frame\"><path d=\"M3.5 8.5V6a2 2 0 0 1 2-2h3\" /><path d=\"M15.5 4h3a2 2 0 0 1 2 2v2.5\" /><path d=\"M20.5 15.5V18a2 2 0 0 1-2 2h-3\" /><path d=\"M8.5 20h-3a2 2 0 0 1-2-2v-2.5\" /></g><g data-part=\"lens\"><circle cx=\"12\" cy=\"12\" r=\"3.25\" /></g>",
  "focal-length": "<g data-part=\"fov\"><path d=\"M5 5h14l-7 9Z\" /></g><path d=\"M5 18.5h14\" /><path d=\"M5 16.5v4\" /><path d=\"M19 16.5v4\" /><circle cx=\"12\" cy=\"14\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" />",
  "focus-distance": "<path d=\"M4 12h16\" /><path d=\"M6.5 9.5 4 12l2.5 2.5\" /><path d=\"M17.5 9.5 20 12l-2.5 2.5\" /><g data-part=\"plane\"><path d=\"M12 5.5v13\" /></g>",
  "sensor-size": "<rect x=\"4\" y=\"6\" width=\"16\" height=\"12\" rx=\"2\" /><g data-part=\"crop\"><rect x=\"8.5\" y=\"9\" width=\"7\" height=\"6\" rx=\"1\" /></g>",
  "safe-frame": "<path d=\"M3.5 8.5V6.5a2 2 0 0 1 2-2h2.5M16 4.5h2.5a2 2 0 0 1 2 2v2M20.5 15.5v2a2 2 0 0 1-2 2H16M8 19.5H5.5a2 2 0 0 1-2-2v-2\" /><g data-part=\"inner\"><rect x=\"7.5\" y=\"8.5\" width=\"9\" height=\"7\" rx=\"1.25\" /></g>",
  "comp-guides": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M14.5 4v16\" /><path d=\"M4 9.5h16\" /><g data-part=\"thirds\"><circle cx=\"14.5\" cy=\"9.5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "camera-track": "<path d=\"M4 7.5V5.5A1.5 1.5 0 0 1 5.5 4h2M16.5 4h2A1.5 1.5 0 0 1 20 5.5v2M20 16.5v2a1.5 1.5 0 0 1-1.5 1.5h-2M7.5 20h-2A1.5 1.5 0 0 1 4 18.5v-2\" /><g data-part=\"path\"><path d=\"M7.25 15.75 11.75 10l5 3.25\" /><circle cx=\"7.25\" cy=\"15.75\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"11.75\" cy=\"10\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"16.75\" cy=\"13.25\" r=\"1.65\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "ortho-views": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><path d=\"M12 4v16\" /><path d=\"M4 12h16\" /><g data-part=\"active\"><circle cx=\"8\" cy=\"8\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "local-view": "<path d=\"M8.5 4.75a8 8 0 0 1 7 0M19.25 8.5a8 8 0 0 1 0 7M15.5 19.25a8 8 0 0 1-7 0M4.75 15.5a8 8 0 0 1 0-7\" /><g data-part=\"obj\"><path d=\"M12 7.5 16 9.75v4.5L12 16.5 8 14.25v-4.5Z\" /></g>",
  "isolate": "<g data-part=\"frame\"><path d=\"M4 8.5V6a2 2 0 0 1 2-2h2.5\" /><path d=\"M15.5 4H18a2 2 0 0 1 2 2v2.5\" /><path d=\"M20 15.5V18a2 2 0 0 1-2 2h-2.5\" /><path d=\"M8.5 20H6a2 2 0 0 1-2-2v-2.5\" /></g><circle cx=\"12\" cy=\"12\" r=\"3.25\" fill=\"currentColor\" stroke=\"none\" />",
  "xray-mode": "<rect x=\"4\" y=\"4\" width=\"11\" height=\"11\" rx=\"2\" /><g data-part=\"back\"><path d=\"M17.5 9H18a2 2 0 0 1 2 2v1.5M20 16.5V18a2 2 0 0 1-2 2h-1.5M12.5 20H11a2 2 0 0 1-2-2v-.5\" /></g>",
  "overlays": "<circle cx=\"10\" cy=\"10\" r=\"5.5\" /><g data-part=\"hud\"><circle cx=\"14.5\" cy=\"14.5\" r=\"5.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "orbit-view": "<path d=\"M12 4.25 16.5 6.75v4.75L12 14l-4.5-2.5V6.75Z\" /><path d=\"M5 12.25C3.75 13 3.25 13.85 3.25 14.75c0 2.05 3.9 3.75 8.75 3.75 4.85 0 8.75-1.7 8.75-3.75 0-.9-.5-1.75-1.75-2.5\" /><g data-part=\"arrow\"><path d=\"m10.75 16.25 2.5 2.25-2.5 2.25\" /></g>",
  "pan-hand": "<g data-part=\"hand\"><path d=\"M18.25 11V7.5a1.5 1.5 0 0 0-3 0V11\" /><path d=\"M15.25 10V5.5a1.5 1.5 0 0 0-3 0V11\" /><path d=\"M12.25 10V6.5a1.5 1.5 0 0 0-3 0v7.5\" /><path d=\"M9.25 13.5 7.5 11.75a1.5 1.5 0 0 0-2.15 2.1L8.75 18a4.5 4.5 0 0 0 3.5 2h1.5a4.5 4.5 0 0 0 4.5-4.5V11\" /></g>",
  "frame-selected": "<g data-part=\"obj\"><rect x=\"9.25\" y=\"9.25\" width=\"5.5\" height=\"5.5\" rx=\"1.25\" /></g><path d=\"m16 8 3.5-3.5\" /><path d=\"M15.75 4.5H19.5v3.75\" /><path d=\"m8 16-3.5 3.5\" /><path d=\"M8.25 19.5H4.5v-3.75\" /><path d=\"M4.5 8V6A1.5 1.5 0 0 1 6 4.5h2\" /><path d=\"M19.5 16v2a1.5 1.5 0 0 1-1.5 1.5h-2\" />",
  "split-viewport": "<rect x=\"3.5\" y=\"4.5\" width=\"17\" height=\"15\" rx=\"2\" /><path d=\"M12 4.5v15\" /><g data-part=\"l\"><path d=\"M8.5 10 6.5 12l2 2\" /></g><g data-part=\"r\"><path d=\"m15.5 10 2 2-2 2\" /></g>",
  "keyframe": "<path d=\"M2.75 12H6.5\" /><path d=\"M17.5 12h3.75\" /><g data-part=\"gem\"><path d=\"M12 3.75 17.75 12 12 20.25 6.25 12Z\"  /><circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "graph-editor": "<path d=\"M5.25 19.25C7.25 10 12 6 19.75 6\" /><g data-part=\"stem\"><path d=\"M5.25 19.25V9.5\" /></g><g data-part=\"handle\"><circle cx=\"5.25\" cy=\"6.75\" r=\"2\" /></g><circle cx=\"19.75\" cy=\"6\" r=\"1.8\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M10.25 19.25h9.5\" />",
  "timeline": "<path d=\"M3.5 7h17\" /><g data-part=\"head\"><path d=\"M9.5 4.5v15\" /></g><rect x=\"3.5\" y=\"11\" width=\"10\" height=\"3.25\" rx=\"1\" /><rect x=\"11.5\" y=\"16.5\" width=\"9\" height=\"3.25\" rx=\"1\" />",
  "dope-sheet": "<path d=\"M3.5 7.5h17\" /><path d=\"M3.5 12.5h17\" /><path d=\"M3.5 17.5h17\" /><g data-part=\"k1\"><path d=\"m8 5.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k2\"><path d=\"m15 10.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k3\"><path d=\"m11 15.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "armature": "<circle cx=\"7\" cy=\"17\" r=\"2.5\" /><g data-part=\"bone\"><circle cx=\"17\" cy=\"7\" r=\"2.25\" /><path d=\"m8.25 14.25 6.5-5.25\" /><path d=\"m9.75 15.75 5.25-6.5\" /></g>",
  "pose-mode": "<circle cx=\"12\" cy=\"5.5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arms\"><path d=\"M5.5 11.5 9.5 10.5h5L18.5 8\" /></g><path d=\"M12 10.5v4.5\" /><path d=\"m8.5 20.5 2-5.5h3l2 5.5\" />",
  "rig-ik": "<circle cx=\"5.5\" cy=\"17\" r=\"2\" /><circle cx=\"11\" cy=\"8.5\" r=\"2\" /><g data-part=\"goal\"><circle cx=\"18.5\" cy=\"14.5\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M18.5 5.5v5.5\" /><path d=\"m16.5 9 2 2 2-2\" /></g><path d=\"m6.5 15.25 3.5-5\" /><path d=\"m12.75 9.75 4 3.25\" />",
  "rig-fk": "<circle cx=\"5.5\" cy=\"18\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"chain\"><circle cx=\"12\" cy=\"12\" r=\"2\" /><circle cx=\"18.5\" cy=\"6\" r=\"2\" /><path d=\"m7.25 16.25 3.25-3\" /><path d=\"m13.5 10.5 3.5-3.25\" /></g><path d=\"M4.5 12.5a6 6 0 0 1 5-4.5\" />",
  "pole-target": "<path d=\"M4.5 19 10 12 4.5 5\" /><circle cx=\"10\" cy=\"12\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12.75 12h1.75\" /><g data-part=\"pole\"><path d=\"m18.25 9 2.75 3-2.75 3-2.75-3Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "constraint": "<g data-part=\"a\"><path d=\"M10 14a4.5 4.5 0 0 1 0-6.5l2-2a4.5 4.5 0 0 1 6.5 6.5l-1 1\" /></g><g data-part=\"b\"><path d=\"M14 10a4.5 4.5 0 0 1 0 6.5l-2 2a4.5 4.5 0 0 1-6.5-6.5l1-1\" /></g>",
  "driver": "<g data-part=\"bolt\"><path d=\"M13.5 3.5 5.5 13h6l-1 7.5 8-9.5h-6Z\" /></g>",
  "shape-key": "<g data-part=\"a\"><circle cx=\"7.5\" cy=\"12\" r=\"4\" /></g><g data-part=\"b\"><rect x=\"13\" y=\"8\" width=\"7.5\" height=\"8\" rx=\"1.5\" /></g><path d=\"M9 5.5c2-1.5 4-1.5 6 0\" /><path d=\"M15 18.5c-2 1.5-4 1.5-6 0\" />",
  "nla-tracks": "<g data-part=\"s1\"><rect x=\"3.5\" y=\"4.5\" width=\"11\" height=\"4\" rx=\"1.25\" /></g><g data-part=\"s2\"><rect x=\"9.5\" y=\"10\" width=\"11\" height=\"4\" rx=\"1.25\" /></g><g data-part=\"s3\"><rect x=\"5\" y=\"15.5\" width=\"11\" height=\"4\" rx=\"1.25\" /></g>",
  "bake-anim": "<path d=\"M4 17.5h16\" /><path d=\"M6 15l2.5 2.5L6 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12 15l2.5 2.5L12 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M18 15l2.5 2.5L18 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arrow\"><path d=\"M12 4v8\" /><path d=\"m9 9 3 3 3-3\" /></g>",
  "pose-library": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"pose\"><circle cx=\"12\" cy=\"9\" r=\"1.75\" /><path d=\"M8.5 13h7\" /><path d=\"M12 13v3.5\" /></g>",
  "mirror-pose": "<path d=\"M12 3.5v3M12 10.5v3M12 17.5v3\" /><g data-part=\"l\"><path d=\"M4 16.5 8 11 4.5 7.5\" /></g><g data-part=\"r\"><path d=\"M20 16.5 16 11l3.5-3.5\" /></g>",
  "particles": "<path d=\"M3.5 11.25 12.75 20.5H3.5Z\" /><g data-part=\"p1\"><circle cx=\"13.5\" cy=\"10.25\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p4\"><circle cx=\"19\" cy=\"5\" r=\"1.95\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p2\"><circle cx=\"11\" cy=\"5.25\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p3\"><circle cx=\"18.75\" cy=\"13\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "track-matte": "<rect x=\"3.5\" y=\"4\" width=\"12.5\" height=\"11.5\" rx=\"2\" /><g data-part=\"back\"><path d=\"M8 15.5V18a2 2 0 0 0 2 2h8.5a2 2 0 0 0 2-2v-6.5a2 2 0 0 0-2-2H16\"  /></g><g data-part=\"hole\"><circle cx=\"9.75\" cy=\"9.75\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "onion-skin": "<g data-part=\"far\"><path d=\"M7 6.7a5.5 5.5 0 0 0 0 10.6\" /></g><g data-part=\"mid\"><path d=\"M10.5 6.7a5.5 5.5 0 0 0 0 10.6\" /></g><circle cx=\"15.5\" cy=\"12\" r=\"5.5\" />",
  "rigid-body": "<g data-part=\"cube\"><path d=\"m12 3.75 6.75 3.5-3.5 6.75L8.5 10.5Z\" /></g><path d=\"M4 19.5h16\" /><path d=\"M5.5 19.5c.5-3.25 2.25-5 4.5-5.5\" />",
  "cloth": "<g data-part=\"cloth\"><path d=\"M6 5h12c.75 5 2 9 2 13.5-2.5 1.75-5.5-1.75-8 0s-5.5 1.75-8 0c0-4.5 1.25-8.5 2-13.5Z\" /><path d=\"M10 8.5c-.25 3.25-.5 5.5-.5 7.5\" /><path d=\"M14 8.5c.25 3.25.5 5.5.5 7.5\" /></g>",
  "fluid": "<path d=\"M3.5 18.25c2-1.75 3.75-1.75 5.75 0s3.75 1.75 5.75 0 3.75-1.75 5.5 0\" /><g data-part=\"drop\"><path d=\"M12 4C9.5 7.25 8 9.25 8 11.25a4 4 0 0 0 8 0C16 9.25 14.5 7.25 12 4Z\" /></g>",
  "smoke-fire": "<path d=\"M12 20c4.25 0 7-2.75 7-6.75 0-3.75-2.75-6.75-7-9.5-.5 3-2.25 4.5-3.75 5.75-.5-1-.75-2-.75-3-1.75 2-2.5 4.25-2.5 6.75C5 17.25 7.75 20 12 20Z\" /><g data-part=\"inner\"><path d=\"M12 16.5c1.5 0 2.5-1.05 2.5-2.5 0-1.35-1-2.35-2.5-3.75-1.5 1.4-2.5 2.4-2.5 3.75 0 1.45 1 2.5 2.5 2.5Z\" /></g>",
  "force-field": "<circle cx=\"12\" cy=\"12\" r=\"1.85\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"12\" cy=\"12\" r=\"4.5\" /><g data-part=\"outer\"><path d=\"M3.75 12A8.25 8.25 0 0 1 15.5 4.5\" /><path d=\"M20.25 12A8.25 8.25 0 0 1 8.5 19.5\" /></g>",
  "collision": "<path d=\"M4 19h16\" /><g data-part=\"bounce\"><path d=\"m5 5.5 7 9 7-9\" /><path d=\"M15.5 5.5H19V9\" /></g>",
  "sim-cache": "<g data-part=\"top\"><ellipse cx=\"12\" cy=\"6.5\" rx=\"7.5\" ry=\"2.75\" /></g><path d=\"M4.5 6.5v11c0 1.5 3.35 2.75 7.5 2.75s7.5-1.25 7.5-2.75v-11\" /><path d=\"M4.5 12c0 1.5 3.35 2.75 7.5 2.75s7.5-1.25 7.5-2.75\" />",
  "bake-sim": "<ellipse cx=\"12\" cy=\"17.25\" rx=\"7.5\" ry=\"2.75\" /><g data-part=\"arrow\"><path d=\"M12 4v8.25\" /><path d=\"m8.5 9 3.5 3.5 3.5-3.5\" /></g>",
  "glare": "<g data-part=\"star\"><path d=\"M12 3v18\" /><path d=\"M3 12h18\" /><path d=\"m7 7 10 10\" /><path d=\"m17 7-10 10\" /></g><circle cx=\"12\" cy=\"12\" r=\"2.25\" fill=\"currentColor\" stroke=\"none\" />",
  "defocus": "<g data-part=\"outer\"><path d=\"M8.5 4.75a8 8 0 0 1 7 0M19.25 8.5a8 8 0 0 1 0 7M15.5 19.25a8 8 0 0 1-7 0M4.75 15.5a8 8 0 0 1 0-7\" /></g><circle cx=\"12\" cy=\"12\" r=\"4\" />",
  "vector-blur": "<g data-part=\"v1\"><path d=\"M4 7h12\" /><path d=\"m13.5 4.5 2.5 2.5-2.5 2.5\" /></g><g data-part=\"v2\"><path d=\"M4 12h16\" /><path d=\"m17.5 9.5 2.5 2.5-2.5 2.5\" /></g><g data-part=\"v3\"><path d=\"M4 17h12\" /><path d=\"m13.5 14.5 2.5 2.5-2.5 2.5\" /></g>",
  "chroma-key": "<path d=\"M11 4H6a2 2 0 0 0-2 2v12a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2v-5\" /><g data-part=\"subj\"><circle cx=\"11\" cy=\"11\" r=\"2.25\" /><path d=\"M7.5 20c.5-2.75 1.75-4 3.5-4s3 1.25 3.5 4\" /></g><g data-part=\"key\"><path d=\"M17.5 4v5\" /><path d=\"M15 6.5h5\" /></g>",
  "vfx-tracker": "<g data-part=\"box\"><rect x=\"4.5\" y=\"4.5\" width=\"15\" height=\"15\" rx=\"2\" /></g><path d=\"M12 2.75v4\" /><path d=\"M12 17.25v4\" /><path d=\"M2.75 12h4\" /><path d=\"M17.25 12h4\" /><circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" />",
  "stabilize": "<g data-part=\"frame\"><rect x=\"5\" y=\"5\" width=\"14\" height=\"14\" rx=\"2\" /><path d=\"M9.5 12h5\" /><path d=\"M12 9.5v5\" /></g><path d=\"M3 10V6.5a1.5 1.5 0 0 1 1.5-1.5\" /><path d=\"M21 14v3.5a1.5 1.5 0 0 1-1.5 1.5\" />",
  "roto": "<path d=\"M5.4 14.25C4.5 9.5 7 6.25 11.15 5.75\" /><path d=\"M14.85 5.8C17.75 6.5 19.25 8.75 19.1 11.65\" /><path d=\"M17.65 14.75C16 17.75 12.25 19 7.8 16.5\" /><g data-part=\"pts\"><circle cx=\"6\" cy=\"16\" r=\"1.85\" /><circle cx=\"13\" cy=\"5.5\" r=\"1.85\" /><circle cx=\"19\" cy=\"13.5\" r=\"1.85\" /></g>",
  "premultiply": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" rx=\"2\" /><g data-part=\"core\"><circle cx=\"12\" cy=\"12\" r=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M4 12h2.5\" /><path d=\"M17.5 12H20\" />",
  "alpha-over": "<g data-part=\"fg\"><rect x=\"4\" y=\"4\" width=\"11\" height=\"11\" rx=\"2\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M15 9h3a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2h-7a2 2 0 0 1-2-2v-3\" />",
  "curves-tone": "<path d=\"M4 4v16h16\" /><path d=\"M6 17.5C9.5 16.25 15.5 7.75 19 6.5\"  /><g data-part=\"knot\"><circle cx=\"12.5\" cy=\"12\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "color-wheels": "<g data-part=\"top\"><circle cx=\"12\" cy=\"7.25\" r=\"3.75\"  /></g><g data-part=\"bl\"><circle cx=\"7.5\" cy=\"15.75\" r=\"3.75\" /></g><g data-part=\"br\"><circle cx=\"16.5\" cy=\"15.75\" r=\"3.75\" /></g>",
  "razor-blade": "<g data-part=\"l\"><path d=\"M8.5 7.5H5a1.5 1.5 0 0 0-1.5 1.5v6a1.5 1.5 0 0 0 1.5 1.5h3.5\" /></g><g data-part=\"r\"><path d=\"M15.5 7.5H19a1.5 1.5 0 0 1 1.5 1.5v6a1.5 1.5 0 0 1-1.5 1.5h-3.5\" /></g><path d=\"M12 3v18\"  />",
  "ripple-trim": "<path d=\"M8.5 5.5H5a1.5 1.5 0 0 0-1.5 1.5v10a1.5 1.5 0 0 0 1.5 1.5h3.5\" /><g data-part=\"trim\"><path d=\"M12 4.5v15\"  /><path d=\"m16.5 8.5 3.5 3.5-3.5 3.5\"  /><path d=\"M12 12h8\"  /></g>",
  "playhead": "<g data-part=\"cti\"><path d=\"M6.75 3.5h10.5v4.5L12 12.5 6.75 8Z\" /><path d=\"M12 12.5v8\" /></g><path d=\"M3.25 16.5h5\" /><path d=\"M15.75 16.5h5\" />",
  "waveform": "<g data-part=\"b1\"><path d=\"M4 9.5v5\" /></g><g data-part=\"b2\"><path d=\"M8 6v12\" /></g><g data-part=\"b3\"><path d=\"M12 3.5v17\"  /></g><g data-part=\"b4\"><path d=\"M16 6.5v11\"  /></g><g data-part=\"b5\"><path d=\"M20 9.5v5\" /></g>",
  "transition": "<rect x=\"3.5\" y=\"5.5\" width=\"17\" height=\"13\" rx=\"2\" /><g data-part=\"x\"><path d=\"m7.5 18.5 9-13\" /><path d=\"m7.5 5.5 9 13\" /></g>",
  "speed-remap": "<path d=\"M5.75 18.25a8 8 0 1 1 12.5 0\" /><g data-part=\"needle\"><path d=\"m12 13 4.5-4.5\" /></g><circle cx=\"12\" cy=\"13\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /><path d=\"m7.25 9.25 1.25 1.25\" />",
  "nest-clip": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"15\" rx=\"2\" /><g data-part=\"clips\"><path d=\"M7.5 10h9\" /><path d=\"M7.5 14.5h6\" /></g>",
  "nle-slip": "<path d=\"M4 5.5v13\" /><path d=\"M20 5.5v13\" /><g data-part=\"media\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" rx=\"1.25\" /><path d=\"M9.5 12h5\" /></g>",
  "nle-slide": "<g data-part=\"clip\"><rect x=\"7\" y=\"6\" width=\"10\" height=\"12\" rx=\"1.5\" /></g><path d=\"M4.5 9.5 2.75 12l1.75 2.5\" /><path d=\"M19.5 9.5 21.25 12l-1.75 2.5\" />",
  "roll-edit": "<g data-part=\"cut\"><path d=\"M12 4v16\" /></g><path d=\"M8.5 9 5.5 12l3 3\" /><path d=\"m15.5 9 3 3-3 3\" /><path d=\"M3.5 12h5\" /><path d=\"M15.5 12h5\" />",
  "nle-lift": "<path d=\"M3.5 18.5h4.5\" /><path d=\"M16 18.5h4.5\" /><g data-part=\"clip\"><rect x=\"7.5\" y=\"4.5\" width=\"9\" height=\"6.25\" rx=\"1.25\" /></g><path d=\"M12 18.5v-5\" /><path d=\"m9.75 15.5 2.25-2.25 2.25 2.25\" />",
  "nle-extract": "<g data-part=\"l\"><path d=\"M3.5 15h4.5v4.5H3.5\" /></g><g data-part=\"r\"><path d=\"M20.5 15H16v4.5h4.5\" /></g><g data-part=\"up\"><path d=\"M12 12.5v-8\" /><path d=\"m9 7.5 3-3 3 3\" /></g>",
  "nle-overwrite": "<path d=\"M3.5 18.5h17\" /><rect x=\"7.5\" y=\"13.5\" width=\"9\" height=\"5\" rx=\"1\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arrow\"><path d=\"M12 4.5v6.5\" /><path d=\"m9 8.5 3 3 3-3\" /></g>",
  "nle-insert": "<g data-part=\"l\"><path d=\"M3.5 16h4.5v4H3.5\" /></g><g data-part=\"r\"><path d=\"M20.5 16H16v4h4.5\" /></g><g data-part=\"down\"><path d=\"M12 4v8.5\" /><path d=\"m9 9.5 3 3 3-3\" /></g>",
  "multicam": "<rect x=\"3.5\" y=\"4.5\" width=\"7\" height=\"6\" rx=\"1.25\" /><rect x=\"13.5\" y=\"4.5\" width=\"7\" height=\"6\" rx=\"1.25\" /><rect x=\"3.5\" y=\"13.5\" width=\"7\" height=\"6\" rx=\"1.25\" /><g data-part=\"live\"><rect x=\"13.5\" y=\"13.5\" width=\"7\" height=\"6\" rx=\"1.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "video-scopes": "<circle cx=\"12\" cy=\"12\" r=\"8\" /><path d=\"M12 4v2.5M12 17.5V20M4 12h2.5M17.5 12H20\" /><circle cx=\"12\" cy=\"12\" r=\"1.25\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"vec\"><path d=\"m12 12 3.25-3.25\" /><circle cx=\"15.25\" cy=\"8.75\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "media-proxy": "<rect x=\"3.5\" y=\"4.5\" width=\"10\" height=\"7.5\" rx=\"1.75\" /><g data-part=\"proxy\"><rect x=\"13\" y=\"13.5\" width=\"7.5\" height=\"6\" rx=\"1.5\" /></g><path d=\"M16.5 6a3 3 0 0 1 3 3\" /><path d=\"M7.5 18a3 3 0 0 1-3-3\" />",
  "conform": "<rect x=\"3.5\" y=\"5.5\" width=\"17\" height=\"13\" rx=\"2\" /><g data-part=\"tick\"><path d=\"m8.5 12 2.5 2.5 4.5-5\" /></g>",
  "play": "<g data-part=\"tri\"><path d=\"M7 5.5a1 1 0 0 1 1.5-.87l10.25 6.5a1 1 0 0 1 0 1.74l-10.25 6.5A1 1 0 0 1 7 18.5Z\" /></g>",
  "pause": "<g data-part=\"l\"><rect x=\"5.25\" y=\"4.5\" width=\"4.5\" height=\"15\" rx=\"1.5\" /></g><g data-part=\"r\"><rect x=\"14.25\" y=\"4.5\" width=\"4.5\" height=\"15\" rx=\"1.5\" /></g>",
  "loop-playback": "<g data-part=\"top\"><path d=\"M4.25 11V9a3 3 0 0 1 3-3H19\" /><path d=\"m16.5 3.5 2.5 2.5-2.5 2.5\" /></g><g data-part=\"bot\"><path d=\"M19.75 13v2a3 3 0 0 1-3 3H5\" /><path d=\"M7.5 15.5 5 18l2.5 2.5\" /></g>",
  "timeline-marker": "<path d=\"M4 6h16\" /><g data-part=\"pin\"><path d=\"M8.5 6h7v4.75L12 14.25 8.5 10.75Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12 14v6\" /></g>",
  "pen-tool": "<g data-part=\"pen\"><path d=\"M11.5 7.5 7 9.75 4.5 19.5l9.75-2.5L16.5 12.5\" /><path d=\"m11.5 7.5 3-3 5 5-3 3Z\" /><path d=\"m4.5 19.5 6.25-6.25\" /><circle cx=\"11.75\" cy=\"12.25\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "boolean-union": "<g data-part=\"body\"><path d=\"M5 4h8a1.5 1.5 0 0 1 1.5 1.5v4h4A1.5 1.5 0 0 1 20 11v8a1.5 1.5 0 0 1-1.5 1.5h-8A1.5 1.5 0 0 1 9 19v-4H5a1.5 1.5 0 0 1-1.5-1.5v-8A1.5 1.5 0 0 1 5 4Z\" /></g><g data-part=\"weld\"><path d=\"M9.5 14.5 14.5 9.5\"  /></g>",
  "boolean-subtract": "<g data-part=\"cut\"><rect x=\"9.5\" y=\"3.5\" width=\"11\" height=\"11\" rx=\"2\"  /></g><path d=\"M9.5 9.5h-4a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h7a2 2 0 0 0 2-2v-4\" />",
  "frame-artboard": "<g data-part=\"tag\"><path d=\"M4 4h6.5\" /></g><rect x=\"4\" y=\"8\" width=\"16\" height=\"12\" rx=\"2\" /><g data-part=\"lines\"><path d=\"M8.5 12h3.5\" /><path d=\"M8.5 15.5h7\" /></g>",
  "auto-layout": "<g data-part=\"top\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"4.5\" rx=\"1.5\" /></g><g data-part=\"gap\"><path d=\"M8 12h8\" /></g><g data-part=\"bot\"><rect x=\"4\" y=\"15.5\" width=\"16\" height=\"4.5\" rx=\"1.5\" /></g>",
  "component": "<path d=\"M6 4h4a1 1 0 0 1 1 1v7a1 1 0 0 0 1 1h7a1 1 0 0 1 1 1v4a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z\" /><g data-part=\"slot\"><rect x=\"14.5\" y=\"4\" width=\"5.5\" height=\"5.5\" rx=\"1\" /></g><circle cx=\"8\" cy=\"16\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" />",
  "mask-clip": "<rect x=\"3.5\" y=\"3.5\" width=\"11\" height=\"11\" rx=\"2\" /><path d=\"M14.5 9A5.5 5.5 0 0 0 9 14.5\" /><g data-part=\"clip\"><path d=\"M19.75 13a5.5 5.5 0 0 1-6.75 6.75\" /></g>",
  "snap-grid": "<g data-part=\"mag\"><path d=\"M4.5 9V13a7.5 7.5 0 0 0 15 0V9\" /><path d=\"M8 9V13a4 4 0 0 0 8 0V9\" /><path d=\"M4.5 9V5h3.5v4Z\" /><path d=\"M16 9V5h3.5v4Z\" /></g><g data-part=\"dot\"><circle cx=\"12\" cy=\"6.5\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "histogram": "<path d=\"M3.5 19.5h17\" /><g data-part=\"b1\"><path d=\"M5.5 19.5V13\" /></g><g data-part=\"b2\"><path d=\"M9.75 19.5V8.5\" /></g><g data-part=\"b3\"><path d=\"M14.25 19.5V4.5\"  /></g><g data-part=\"b4\"><path d=\"M18.5 19.5V11\" /></g>",
  "eyedropper": "<g data-part=\"all\"><path d=\"M14.75 4.25a2.83 2.83 0 0 1 4 4L17 10l-4-4Z\" /><path d=\"m12.5 6.5 5 5-7.5 7.5H5v-5Z\"  /><path d=\"m11 5 8 8\" /></g>",
  "lasso-select": "<g data-part=\"loop\"><path d=\"M9 16.25C5 15.75 3.5 13 4 9.75 4.5 6.25 8 4 12.5 4c4.5 0 7.5 2.5 7.5 6 0 3.25-2.75 5.75-6.75 6.25\" /></g><g data-part=\"knot\"><circle cx=\"10.5\" cy=\"16.25\" r=\"2\" /><path d=\"M9.75 18.25c-.5 1.5-2 2.25-3.75 2\" /></g>",
  "magic-wand": "<path d=\"M9.5 5H5.5A1.5 1.5 0 0 0 4 6.5v12A1.5 1.5 0 0 0 5.5 20h12a1.5 1.5 0 0 0 1.5-1.5v-4\" /><g data-part=\"star\"><path d=\"M16.5 4v7\" /><path d=\"M13 7.5h7\" /></g><g data-part=\"pt\"><circle cx=\"9.5\" cy=\"14.5\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "clone-stamp": "<circle cx=\"7.5\" cy=\"7.5\" r=\"3.5\" /><g data-part=\"dst\"><circle cx=\"16.5\" cy=\"16.5\" r=\"3.5\" /><circle cx=\"16.5\" cy=\"16.5\" r=\"1.15\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"arc\"><path d=\"M14 5.5a5 5 0 0 1 4.5 4.5\" /></g>",
  "healing-patch": "<g data-part=\"patch\"><path d=\"M6.05 13.05 13.05 6.05a3.5 3.5 0 0 1 4.9 4.9l-7 7a3.5 3.5 0 0 1-4.9-4.9Z\" /><path d=\"m7.85 11.25 4.9 4.9\" /><path d=\"m11.25 7.85 4.9 4.9\" /><circle cx=\"12\" cy=\"12\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "pathfinder": "<rect x=\"4\" y=\"4\" width=\"10.5\" height=\"10.5\" rx=\"1.75\" /><rect x=\"9.5\" y=\"9.5\" width=\"10.5\" height=\"10.5\" rx=\"1.75\" /><g data-part=\"core\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "offset-path": "<g data-part=\"outer\"><path d=\"M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2\" /></g><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\" rx=\"1.25\" />",
  "simplify-path": "<g data-part=\"curve\"><path d=\"M4.5 18C7 6.5 17 6.5 19.5 18\" /></g><circle cx=\"4.5\" cy=\"18\" r=\"1.85\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"19.5\" cy=\"18\" r=\"1.85\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M8.5 5.5h7\" />",
  "join-paths": "<g data-part=\"l\"><path d=\"M4.5 18.5C4.5 11.5 7 8 9.5 8\" /></g><g data-part=\"r\"><path d=\"M19.5 18.5C19.5 11.5 17 8 14.5 8\" /></g><rect x=\"9.5\" y=\"5.5\" width=\"5\" height=\"5\" rx=\"1\" />",
  "text-type": "<g data-part=\"stem\"><path d=\"M5 6.5V5h14v1.5\" /><path d=\"M12 5v14.5\" /></g><path d=\"M9 19.5h6\" />",
  "layout-constraints": "<g data-part=\"box\"><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\" rx=\"1.5\" /></g><path d=\"M12 3.5V8\" /><path d=\"M12 16v4.5\" /><path d=\"M3.5 12H8\" /><path d=\"M16 12h4.5\" />",
  "variants": "<path d=\"M4 8V6a2 2 0 0 1 2-2h2M16 4h2a2 2 0 0 1 2 2v2M20 16v2a2 2 0 0 1-2 2h-2M8 20H6a2 2 0 0 1-2-2v-2\" /><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"3.25\" rx=\"0.75\" /><g data-part=\"v2\"><rect x=\"7.5\" y=\"13.25\" width=\"9\" height=\"3.25\" rx=\"0.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "prototype": "<rect x=\"3.5\" y=\"4.5\" width=\"6\" height=\"6\" rx=\"1.5\" /><rect x=\"14.5\" y=\"13.5\" width=\"6\" height=\"6\" rx=\"1.5\" /><g data-part=\"flow\"><path d=\"M6.5 10.5v4a2 2 0 0 0 2 2h4\" /><path d=\"m10.75 14.5 2 2-2 2\" /></g>",
  "group": "<g data-part=\"bounds\"><path d=\"M4 7.5V5.5A1.5 1.5 0 0 1 5.5 4h2\" /><path d=\"M16.5 4h2A1.5 1.5 0 0 1 20 5.5v2\" /><path d=\"M20 16.5v2a1.5 1.5 0 0 1-1.5 1.5h-2\" /><path d=\"M7.5 20h-2A1.5 1.5 0 0 1 4 18.5v-2\" /></g><rect x=\"7.5\" y=\"7.5\" width=\"4.5\" height=\"4.5\" rx=\"1\" /><rect x=\"12\" y=\"12\" width=\"4.5\" height=\"4.5\" rx=\"1\" />",
  "ungroup": "<g data-part=\"a\"><rect x=\"4\" y=\"4\" width=\"6.5\" height=\"6.5\" rx=\"1.5\" /></g><g data-part=\"b\"><rect x=\"13.5\" y=\"13.5\" width=\"6.5\" height=\"6.5\" rx=\"1.5\" /></g><path d=\"M15 4h5v5\" /><path d=\"M9 20H4v-5\" />",
  "undo": "<g data-part=\"arrow\"><path d=\"M8.5 6 4.5 10l4 4\" /><path d=\"M5 10h9.5a5 5 0 0 1 0 10H10\" /></g>",
  "redo": "<g data-part=\"arrow\"><path d=\"m15.5 6 4 4-4 4\" /><path d=\"M19 10H9.5a5 5 0 0 0 0 10H14\" /></g>",
  "save": "<g data-part=\"disk\"><path d=\"M6 4h10l4 4v10a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2Z\" /><path d=\"M8 4v5h7V4\" /><rect x=\"8\" y=\"13.5\" width=\"8\" height=\"6.5\" rx=\"1\" /></g>",
  "export": "<path d=\"M4.5 14v4a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-4\" /><g data-part=\"arrow\"><path d=\"M12 14V4\" /><path d=\"m8.5 7.5 3.5-3.5 3.5 3.5\" /></g>",
  "import": "<path d=\"M4.5 14v4a2 2 0 0 0 2 2h11a2 2 0 0 0 2-2v-4\" /><g data-part=\"arrow\"><path d=\"M12 4v10\" /><path d=\"m8.5 10.5 3.5 3.5 3.5-3.5\" /></g>",
  "duplicate": "<g data-part=\"copy\"><rect x=\"8.5\" y=\"8.5\" width=\"11.5\" height=\"11.5\" rx=\"2\" /></g><path d=\"M15.5 8.5V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v7.5a2 2 0 0 0 2 2h2.5\" />",
  "delete": "<g data-part=\"lid\"><path d=\"M4.5 7h15\" /><path d=\"M9.5 4h5\" /></g><path d=\"M6.5 7v11a2 2 0 0 0 2 2h7a2 2 0 0 0 2-2V7\" /><path d=\"M10 11v5\" /><path d=\"M14 11v5\" />",
  "visibility": "<path d=\"M3 12s3.5-6 9-6 9 6 9 6-3.5 6-9 6-9-6-9-6Z\" /><g data-part=\"pupil\"><circle cx=\"12\" cy=\"12\" r=\"2.75\" /></g>",
  "lock": "<rect x=\"5\" y=\"10.5\" width=\"14\" height=\"9.5\" rx=\"2\" /><g data-part=\"shackle\"><path d=\"M8.5 10.5V7.5a3.5 3.5 0 0 1 7 0v3\" /></g><circle cx=\"12\" cy=\"15.25\" r=\"1.4\" fill=\"currentColor\" stroke=\"none\" />",
  "search": "<g data-part=\"loupe\"><circle cx=\"10.5\" cy=\"10.5\" r=\"6.25\" /><path d=\"m15.25 15.25 4.75 4.75\" /></g>",
  "filter": "<g data-part=\"funnel\"><path d=\"M4 5h16l-6 7.25v5.25l-4 2v-7.25Z\" /></g>",
  "sort": "<g data-part=\"up\"><path d=\"M7.5 5v14\" /><path d=\"m4.5 8 3-3 3 3\" /></g><g data-part=\"dn\"><path d=\"M16.5 19V5\" /><path d=\"m13.5 16 3 3 3-3\" /></g>",
  "preferences": "<g data-part=\"hex\"><path d=\"M12 4.25 18.75 8v8L12 19.75 5.25 16V8Z\" /><circle cx=\"12\" cy=\"12\" r=\"2.75\" /></g>",
  "hotkeys": "<rect x=\"3.5\" y=\"6\" width=\"17\" height=\"12\" rx=\"2\" /><g data-part=\"keys\"><path d=\"M7.5 10h2\" /><path d=\"M11 10h2\" /><path d=\"M14.5 10h2\" /><path d=\"M8 14h8\" /></g>",
  "measure": "<path d=\"M5 19 19 5\" /><path d=\"m7 13 2 2\" /><path d=\"m10 10 2 2\" /><path d=\"m13 7 2 2\" /><g data-part=\"a\"><path d=\"M4 15.5V20h4.5\" /></g><g data-part=\"b\"><path d=\"M15.5 4H20v4.5\" /></g>",
  "annotate": "<path d=\"M4.5 15.5c2.25-6.25 4.75-6.25 7-1.25s5 4.25 7.5-5.75\" /><g data-part=\"tip\"><circle cx=\"19.5\" cy=\"6\" r=\"1.85\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M4.5 19.5h15\" />",
  "bookmark": "<g data-part=\"ribbon\"><path d=\"M6.5 4.5h11a1.5 1.5 0 0 1 1.5 1.5v14l-7-4-7 4V6a1.5 1.5 0 0 1 1.5-1.5Z\" /></g>",
  "collection": "<path d=\"M4 7a2 2 0 0 1 2-2h4l2 2.5h6a2 2 0 0 1 2 2V17a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2Z\" /><g data-part=\"items\"><path d=\"M8 12.5h8\" /><path d=\"M8 15.75h5\" /></g>",
  "outliner": "<rect x=\"4\" y=\"4\" width=\"5\" height=\"5\" rx=\"1\" /><path d=\"M6.5 9v9.5h4\" /><path d=\"M6.5 13.5h4\" /><g data-part=\"c1\"><path d=\"M13.5 13.5h6.5\" /></g><g data-part=\"c2\"><path d=\"M13.5 18.5h6.5\" /></g>",
  "properties": "<path d=\"M4 6.5h16\" /><path d=\"M4 12h16\" /><path d=\"M4 17.5h16\" /><g data-part=\"k1\"><circle cx=\"8.5\" cy=\"6.5\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k2\"><circle cx=\"15.5\" cy=\"12\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k3\"><circle cx=\"10.5\" cy=\"17.5\" r=\"2\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "modifier-stack": "<g data-part=\"flow\"><path d=\"M5.5 4.5V19\" /><path d=\"m3.5 17 2 2 2-2\" /></g><rect x=\"10\" y=\"4.5\" width=\"10\" height=\"5.5\" rx=\"1.5\" /><g data-part=\"out\"><rect x=\"10\" y=\"13\" width=\"10\" height=\"5.5\" rx=\"1.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "multires": "<path d=\"M4 7.5V5.5A1.5 1.5 0 0 1 5.5 4h2\" /><path d=\"M16.5 4h2A1.5 1.5 0 0 1 20 5.5v2\" /><path d=\"M20 16.5v2a1.5 1.5 0 0 1-1.5 1.5h-2\" /><path d=\"M7.5 20h-2A1.5 1.5 0 0 1 4 18.5v-2\" /><g data-part=\"lvl\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" rx=\"1.25\" /><path d=\"M12 7.5v9\" /><path d=\"M7.5 12h9\" /></g>",
  "apply": "<path d=\"M20 11.5V18a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V6a2 2 0 0 1 2-2h9.5\" /><g data-part=\"check\"><path d=\"m8.5 11.5 3 3 8.5-8.5\" /></g>",
  "clear": "<g data-part=\"x\"><path d=\"M6 6l12 12\" /><path d=\"M18 6 6 18\" /></g>",
  "sculta": "<g data-part=\"sphere\"><circle cx=\"15\" cy=\"9\" r=\"6\" /></g><path d=\"M9 9H5a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h8a2 2 0 0 0 2-2v-4\" />",
  "hullyeah": "<g data-part=\"hull\"><path d=\"M3.75 3.75h9.75l6.75 6.75v8.5a1.25 1.25 0 0 1-1.25 1.25H8.25L3.75 15.75V3.75Z\" /></g><g data-part=\"pts\"><circle cx=\"8.6\" cy=\"8.25\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"15.75\" cy=\"14.6\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /><circle cx=\"10.1\" cy=\"15.4\" r=\"1.35\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "bonedry": "<path d=\"M3.75 20.5h9\" /><path d=\"M8.25 16.5v4\" /><circle cx=\"8.25\" cy=\"13.9\" r=\"2.6\" /><g data-part=\"arm\"><circle cx=\"15.4\" cy=\"6.75\" r=\"2.6\" /><path d=\"m10.1 12.05 3.45-3.45\" /><path d=\"m17.25 8.6 3 3\" /></g>",
  "jolteon": "<path d=\"M3 19.5h18\" /><g data-part=\"ray\"><path d=\"m4 5 8 8 8-8\" /><path d=\"M15.5 5H20v4.5\" /></g>",
  "rootcause": "<path d=\"M4.5 20.25h15\" /><g data-part=\"plant\"><path d=\"M12 20.25v-12\" /><path d=\"m12 15.25-6-6\" /><path d=\"m12 15.25 6-6\" /><path d=\"M8.25 4.5 12 8.25l3.75-3.75\" /></g>",
  "clipen": "<rect x=\"9.75\" y=\"5.5\" width=\"4.5\" height=\"4.5\" rx=\"1\" /><g data-part=\"lbar\"><path d=\"M5.25 7.75h4.5\" /></g><g data-part=\"rbar\"><path d=\"M14.25 7.75h4.5\" /></g><g data-part=\"ldot\"><circle cx=\"3.5\" cy=\"7.75\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"rdot\"><circle cx=\"20.5\" cy=\"7.75\" r=\"1.75\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M9.75 9.25C6.4 10.75 5 14.5 5 20.5\" /><path d=\"M14.25 9.25C17.6 10.75 19 14.5 19 20.5\" />",
  "planner": "<g data-part=\"in\"><rect x=\"3\" y=\"4\" width=\"5\" height=\"5\" rx=\"1\" /><rect x=\"3\" y=\"15\" width=\"5\" height=\"5\" rx=\"1\" /></g><g data-part=\"out\"><rect x=\"15.5\" y=\"9.5\" width=\"5.5\" height=\"5\" rx=\"1\" /></g><path d=\"M8 6.5h1.5a2 2 0 0 1 2 2v7a2 2 0 0 1-2 2H8\" /><g data-part=\"wire\"><path d=\"M11.5 12h4\" /></g>",
  "solid": "<g data-part=\"cube\"><path d=\"M12 3 20.25 7.75v8.5L12 21 3.75 16.25v-8.5Z\" /><path d=\"M3.75 7.75 12 12.5l8.25-4.75\" /><path d=\"M12 12.5V21\" /></g>",
  "wireframe": "<g data-part=\"cube\"><path d=\"M9.5 4H20v10.5L14.5 20H4V9.5Z\" /><path d=\"M4 9.5h10.5V20\" /><path d=\"M9.5 6.5v8h8\" /><path d=\"m14.5 9.5 5.5-5.5\" /><path d=\"m6 18 3.5-3.5\" /></g>",
  "splat": "<g data-part=\"s1\"><ellipse cx=\"7.35\" cy=\"7.1\" rx=\"4.5\" ry=\"2.4\" transform=\"rotate(-45 7.35 7.1)\" /></g><g data-part=\"s2\"><ellipse cx=\"18.15\" cy=\"10.25\" rx=\"3.75\" ry=\"2.1\" transform=\"rotate(45 18.15 10.25)\" /></g><g data-part=\"s3\"><ellipse cx=\"11.1\" cy=\"18.2\" rx=\"5.25\" ry=\"2.45\" /></g>",
  "sdf": "<circle cx=\"12\" cy=\"12\" r=\"1.5\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"mid\"><circle cx=\"12\" cy=\"12\" r=\"5\" /></g><g data-part=\"outer\"><path d=\"M4.85 7.875a8.25 8.25 0 0 1 14.3 0\" /><path d=\"M19.15 16.125a8.25 8.25 0 0 1-14.3 0\" /></g>",
  "soft-body": "<g data-part=\"mesh\"><path d=\"M4 5c4.5-2 11.5 2 16 0 2 4.5-2 9.5 0 14-4.5 2-11.5-2-16 0-2-4.5 2-9.5 0-14Z\" /><path d=\"M4.6 12c4.5-1.7 10.3 1.7 14.8 0\" /></g>"
};

const SHARP_PATHS: Record<StudioIconName, string> = {
  "extrude": "<g data-part=\"prism\"><path d=\"M4 10l8-4 8 4v7l-8 4-8-4Z\" /><path d=\"m4 10 8 4 8-4\" stroke-linecap=\"butt\" /><path d=\"M12 14v7\" stroke-linecap=\"butt\" /></g><g data-part=\"stem\"><path d=\"M12 6V3\" stroke-linecap=\"butt\" /></g>",
  "bevel": "<path d=\"M4 20V4h8l8 8v8Z\" /><g data-part=\"tick\"><path d=\"M17.5 4H20v2.5\" /></g>",
  "loft": "<g data-part=\"body\"><path d=\"M6 5h12\" /><path d=\"M8 12h8\" /><path d=\"M4.5 19h15\" /><path d=\"M6 5 8 12 4.5 19\" stroke-linecap=\"butt\" /><path d=\"M18 5 16 12 19.5 19\" stroke-linecap=\"butt\" /></g>",
  "revolve": "<path d=\"M12 3v12.5\"  /><g data-part=\"wing\"><path d=\"M12 5.5h4.5L19 10.5l-2.5 5H12\" stroke-linecap=\"butt\" /></g><g data-part=\"arc\"><path d=\"M6.5 17 9.5 19.75h5.5L18.5 17.5\"  stroke-linecap=\"butt\" /></g><path d=\"M5.5 8.5v6\" stroke-linecap=\"butt\" />",
  "subdivide": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><g data-part=\"sub\"><path d=\"M16 4v8\" stroke-linecap=\"butt\" /><path d=\"M12 8h8\" stroke-linecap=\"butt\" /></g>",
  "loop-cut": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"15\" /><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><g data-part=\"cut\"><path d=\"M12 2.75v18.5\"  stroke-linecap=\"butt\" /><rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "mirror": "<path d=\"M12 3v3\" /><path d=\"M12 10.5v3\" /><path d=\"M12 18v3\" /><path d=\"M6.5 5.5H7.75v13H3.5v-2Z\" fill=\"currentColor\" /><g data-part=\"clone\"><path d=\"M17.5 5.5H16.25v13H20.5v-2Z\" /></g>",
  "cloner": "<rect x=\"4\" y=\"5\" width=\"6.5\" height=\"14\" /><g data-part=\"c1\"><path d=\"M15 6.5v11\" /></g><g data-part=\"c2\"><path d=\"M20 8.5v7\" /></g><rect x=\"6.25\" y=\"11\" width=\"2\" height=\"2\" fill=\"currentColor\" stroke=\"none\" />",
  "sweep": "<path d=\"M5.5 16.5V10L10 6.5h6.5\" stroke-linecap=\"butt\" /><rect x=\"3.5\" y=\"16.5\" width=\"4\" height=\"4\" /><g data-part=\"tip\"><rect x=\"16.5\" y=\"4.5\" width=\"4\" height=\"4\" /></g><path d=\"M10.5 19.5v-4.5L14 11.5h5.5\" stroke-linecap=\"butt\" />",
  "shell": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"inner\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" /></g><path d=\"M4 12h4.5\" stroke-linecap=\"butt\" />",
  "sketch": "<g data-part=\"plane\"><path d=\"M13.75 4.5 19.25 10l-8.5 8.5-4.75 1 1-4.75Z\" stroke-linejoin=\"bevel\" /><path d=\"m11.5 6.75 5.5 5.5\" stroke-linecap=\"butt\" /></g><path d=\"M4 19.5h16\" />",
  "spin-screw": "<path d=\"M12 3v18\" stroke-linecap=\"butt\" /><g data-part=\"t1\"><path d=\"M6.5 7 12 4.75 17.5 7\" /></g><g data-part=\"t2\"><path d=\"M6.5 12.5 12 10.25 17.5 12.5\" /></g><g data-part=\"t3\"><path d=\"M6.5 18 12 15.75 17.5 18\" /></g>",
  "array-grid": "<rect x=\"4\" y=\"4\" width=\"6\" height=\"6\" /><g data-part=\"c1\"><rect x=\"14\" y=\"4\" width=\"6\" height=\"6\" /></g><g data-part=\"c2\"><rect x=\"4\" y=\"14\" width=\"6\" height=\"6\" /></g><g data-part=\"c3\"><rect x=\"14\" y=\"14\" width=\"6\" height=\"6\" /></g>",
  "lattice": "<g data-part=\"cage\"><path d=\"M4 6.75 8.5 4.75 15.5 8.25 20 6.25\" /><path d=\"M4 12.25 8.5 10.25 15.5 13.75 20 11.75\" /><path d=\"M4 17.75 8.5 15.75 15.5 19.25 20 17.25\" /><path d=\"M4 6.75v11\" stroke-linecap=\"butt\" /><path d=\"M12 6.5v11\" stroke-linecap=\"butt\" /><path d=\"M20 6.25v11\" stroke-linecap=\"butt\" /></g>",
  "solidify": "<g data-part=\"top\"><path d=\"M4 9.5 12 5l8 4.5-8 4.5Z\" /></g><path d=\"M4 9.5v5L12 19l8-4.5v-5\" stroke-linecap=\"butt\" /><path d=\"M12 14v5\" stroke-linecap=\"butt\" />",
  "shrinkwrap": "<path d=\"M4 17.5V14l4-4h8l4 4v3.5\" /><path d=\"M5.5 6.5h13\" /><g data-part=\"proj\"><path d=\"M12 4v6.5\" stroke-linecap=\"butt\" /><path d=\"m9.5 8 2.5 2.5L14.5 8\" stroke-linecap=\"butt\" /></g>",
  "knife": "<g data-part=\"blade\"><path d=\"M4.5 19.5 19.5 4.5\" stroke-linecap=\"butt\" /><path d=\"M4.5 13.5 13.5 4.5H19.5V10.5L10.5 19.5\" /></g><rect x=\"3.25\" y=\"18.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "knife-project": "<g data-part=\"proj\"><rect x=\"8\" y=\"4\" width=\"8\" height=\"4.5\" /><path d=\"M9 8.5v4.5\" stroke-linecap=\"butt\" /><path d=\"M15 8.5v4.5\" stroke-linecap=\"butt\" /></g><path d=\"M4 19.5 7.5 13h9l3.5 6.5Z\" /><path d=\"M9.5 16.25h5\" stroke-linecap=\"butt\" />",
  "inset": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"inner\"><rect x=\"9\" y=\"9\" width=\"6\" height=\"6\" /></g><path d=\"m4.75 4.75 2 2\" stroke-linecap=\"butt\" /><path d=\"m19.25 4.75-2 2\" stroke-linecap=\"butt\" /><path d=\"m4.75 19.25 2-2\" stroke-linecap=\"butt\" /><path d=\"m19.25 19.25-2-2\" stroke-linecap=\"butt\" />",
  "bridge": "<rect x=\"3.5\" y=\"5\" width=\"4.5\" height=\"14\" /><rect x=\"16\" y=\"5\" width=\"4.5\" height=\"14\" /><g data-part=\"rails\"><path d=\"M8 9h8\" stroke-linecap=\"butt\" /><path d=\"M8 15h8\" stroke-linecap=\"butt\" /></g>",
  "merge-weld": "<g data-part=\"v1\"><path d=\"M5.5 6.5 11.5 11.5\" stroke-linecap=\"butt\" /><rect x=\"3.75\" y=\"4.75\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"v2\"><path d=\"M5.5 17.5 11.5 12.5\" stroke-linecap=\"butt\" /><rect x=\"3.75\" y=\"16.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M15.5 12H20\" stroke-linecap=\"butt\" /><g data-part=\"core\"><rect x=\"11\" y=\"10\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "weld-distance": "<path d=\"M4.5 8V4.5H8M16 4.5h3.5V8M19.5 16v3.5H16M8 19.5H4.5V16\" /><g data-part=\"l\"><rect x=\"7.75\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"r\"><rect x=\"13.25\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "smooth": "<g data-part=\"curve\"><path d=\"M4.5 18.5 7.5 11.5 13 7 19.5 5.5\" /></g><path d=\"M4.5 10.5V5.5h5\" /><path d=\"M4.5 18.5h15\" /><rect x=\"18\" y=\"4\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" />",
  "decimate": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><g data-part=\"tris\"><path d=\"M4 12h8\" stroke-linecap=\"butt\" /><path d=\"M4 4l8 8\" stroke-linecap=\"butt\" /><path d=\"M4 20l8-8\" stroke-linecap=\"butt\" /></g>",
  "fill-cap": "<path d=\"M4 12.5v3.5L12 20l8-4v-3.5\" /><path d=\"M12 16v4\" stroke-linecap=\"butt\" /><g data-part=\"cap\"><path d=\"M4.5 8 12 4.25 19.5 8 12 11.75Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "edge-slide": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"edge\"><path d=\"M10.5 4v16\" stroke-linecap=\"butt\" /><path d=\"m14 9.5 2.5 2.5-2.5 2.5\" stroke-linecap=\"butt\" /></g>",
  "vertex-slide": "<path d=\"M4 17.5 12 6.5 20 17.5Z\" /><path d=\"M4 17.5h16\" stroke-linecap=\"butt\" /><g data-part=\"vtx\"><rect x=\"10\" y=\"4.5\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /><path d=\"m16.5 5 2 2-2 2\" stroke-linecap=\"butt\" /></g>",
  "rip-edge": "<g data-part=\"l\"><path d=\"M4 4.5h6L8 19.5H4Z\" /></g><g data-part=\"r\"><path d=\"M20 4.5h-6l2 15h4Z\" /></g>",
  "dissolve": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"seam\"><path d=\"M12 7v2\" stroke-linecap=\"butt\" /><path d=\"M12 11.5v1\" stroke-linecap=\"butt\" /><path d=\"M12 15v2\" stroke-linecap=\"butt\" /></g>",
  "split-mesh": "<g data-part=\"l\"><rect x=\"3.5\" y=\"5\" width=\"6.5\" height=\"14\" /></g><g data-part=\"r\"><rect x=\"14\" y=\"5\" width=\"6.5\" height=\"14\" /></g>",
  "separate": "<path d=\"M4 10.5V20h11.5v-5.5\" /><g data-part=\"part\"><rect x=\"11.5\" y=\"4\" width=\"8.5\" height=\"8.5\" /><path d=\"m14 10 3.5-3.5\" stroke-linecap=\"butt\" /></g>",
  "join-mesh": "<g data-part=\"a\"><rect x=\"4\" y=\"10.5\" width=\"9.5\" height=\"9.5\" /></g><g data-part=\"b\"><rect x=\"10.5\" y=\"4\" width=\"9.5\" height=\"9.5\" /></g><rect x=\"10.5\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" />",
  "pivot-origin": "<g data-part=\"arms\"><path d=\"M12 2.75v4.75\" /><path d=\"M12 16.5v4.75\" /><path d=\"M2.75 12h4.75\" /><path d=\"M16.5 12h4.75\" /></g><g data-part=\"core\"><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\"  /><rect x=\"10.6\" y=\"10.6\" width=\"2.8\" height=\"2.8\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "move": "<g data-part=\"gizmo\"><path d=\"M12 3.5v17\" stroke-linecap=\"butt\" /><path d=\"M3.5 12h17\" stroke-linecap=\"butt\" /><path d=\"m9.5 6 2.5-2.5L14.5 6\" stroke-linecap=\"butt\" /><path d=\"m9.5 18 2.5 2.5 2.5-2.5\" stroke-linecap=\"butt\" /><path d=\"M6 9.5 3.5 12 6 14.5\" stroke-linecap=\"butt\" /><path d=\"M18 9.5 20.5 12 18 14.5\" stroke-linecap=\"butt\" /></g>",
  "rotate": "<g data-part=\"arc\"><path d=\"M19.5 12v3.5l-4 4h-7l-4-4v-7l4-4H15\" /><path d=\"M17.5 3.5v3.75h-3.75\" /></g><rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "scale": "<rect x=\"4\" y=\"12.5\" width=\"7.5\" height=\"7.5\" /><g data-part=\"arrow\"><path d=\"M14 4h6v6\" /><path d=\"m11.5 12.5 8.25-8.25\" stroke-linecap=\"butt\" /></g>",
  "gizmo-toggle": "<g data-part=\"triad\"><path d=\"M12 5.25v8.25\" stroke-linecap=\"butt\" /><path d=\"m12 13.5 7 4\" stroke-linecap=\"butt\" /><path d=\"m12 13.5-7 4\" stroke-linecap=\"butt\" /><rect x=\"10.5\" y=\"4\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17.5\" y=\"16\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"3.5\" y=\"16\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-vertex": "<rect x=\"5\" y=\"5\" width=\"14\" height=\"14\" /><g data-part=\"verts\"><rect x=\"3.25\" y=\"3.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17.25\" y=\"3.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"3.25\" y=\"17.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17.25\" y=\"17.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-edge": "<path d=\"M5 10v9.5h14V10\" /><g data-part=\"edge\"><path d=\"M4.5 5.5h15\" stroke-linecap=\"butt\" /><rect x=\"3\" y=\"4\" width=\"3.25\" height=\"3.25\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17.75\" y=\"4\" width=\"3.25\" height=\"3.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-face": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"face\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "select-box": "<g data-part=\"box\"><path d=\"M4 8V4h4\" /><path d=\"M16 4h4v4\" /><path d=\"M20 16v4h-4\" /><path d=\"M8 20H4v-4\" /><path d=\"M11 4h2\" stroke-linecap=\"butt\" /><path d=\"M11 20h2\" stroke-linecap=\"butt\" /><path d=\"M4 11v2\" stroke-linecap=\"butt\" /><path d=\"M20 11v2\" stroke-linecap=\"butt\" /></g>",
  "select-circle": "<g data-part=\"ring\"><path d=\"M8.5 4h7M20 8.5v7M15.5 20h-7M4 15.5v-7\" /></g><rect x=\"10.25\" y=\"10.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" />",
  "align-objects": "<path d=\"M4.5 3.5v17\" /><g data-part=\"b1\"><rect x=\"8.5\" y=\"5.5\" width=\"11.5\" height=\"4.5\" /></g><g data-part=\"b2\"><rect x=\"8.5\" y=\"14\" width=\"7.5\" height=\"4.5\" /></g>",
  "distribute": "<g data-part=\"l\"><path d=\"M4 4v16\" /></g><g data-part=\"r\"><path d=\"M20 4v16\" /></g><rect x=\"9.25\" y=\"6.5\" width=\"5.5\" height=\"11\" />",
  "proportional-edit": "<g data-part=\"curve\"><path d=\"M4.5 18.25h2.25L9.75 7.25h4.5l3 11h2.25\" /></g><g data-part=\"apex\"><rect x=\"9.75\" y=\"5\" width=\"4.5\" height=\"4.5\" fill=\"currentColor\" stroke=\"none\" /></g><rect x=\"3.25\" y=\"17\" width=\"2.75\" height=\"2.75\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"18\" y=\"17\" width=\"2.75\" height=\"2.75\" fill=\"currentColor\" stroke=\"none\" />",
  "magnet-snap": "<g data-part=\"mag\"><path d=\"M4 5h4.25v10.5h7.5V5H20v12L17 20H7l-3-3Z\" /><path d=\"M4 9.25h4.25\" stroke-linecap=\"butt\" /><path d=\"M15.75 9.25H20\" stroke-linecap=\"butt\" /></g>",
  "invert-select": "<path d=\"M3.5 7V3.5H7M17 3.5h3.5V7M20.5 17v3.5H17M7 20.5H3.5V17\" /><g data-part=\"core\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" /><path d=\"M16 8v8H8Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "flip-normals": "<path d=\"M4 12h16\" /><g data-part=\"up\"><path d=\"M12 9V4\" stroke-linecap=\"butt\" /><path d=\"m9 6.75 3-3 3 3\" stroke-linecap=\"butt\" /></g><g data-part=\"dn\"><path d=\"M12 15v5\" stroke-linecap=\"butt\" /><path d=\"m9 17.25 3 3 3-3\" stroke-linecap=\"butt\" /></g>",
  "sculpt": "<g data-part=\"clay\"><path d=\"M3.5 19.5h2L9 14.5h3l3.5 5h5H3.5Z\" /></g><g data-part=\"brush\"><path d=\"M20 4 13 9.25\"  /><rect x=\"8.85\" y=\"8.6\" width=\"3.8\" height=\"3.8\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "weight-paint": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"mid\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" /></g><g data-part=\"core\"><rect x=\"10.5\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "sculpt-draw": "<path d=\"M3.5 16.5 7.5 11.25h9l4 5.25\" /><path d=\"M3.5 19.5h17\" /><g data-part=\"arrow\"><path d=\"M12 4v5.25\" stroke-linecap=\"butt\" /><path d=\"m9.5 6.5 2.5-2.5L14.5 6.5\" stroke-linecap=\"butt\" /></g>",
  "sculpt-grab": "<path d=\"M4 16h3L11.5 7.5 16 7l4 4\" /><g data-part=\"pull\"><path d=\"M14.5 4.25 19.5 5.75l-1.5 5\" /></g><rect x=\"10.5\" y=\"9.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M4 19.5h16\" />",
  "sculpt-smooth": "<g data-part=\"wave\"><path d=\"m3.5 7.5 3.25-2.25 3.5 2.25 3.5-2.25 3.5 2.25 3.25-2\" /></g><path d=\"M3.5 18.5h17\" /><path d=\"M12 11v4\" stroke-linecap=\"butt\" /><path d=\"m9.5 12.75 2.5 2.5 2.5-2.5\" stroke-linecap=\"butt\" />",
  "sculpt-inflate": "<g data-part=\"orb\"><path d=\"M9.5 7h5L17 9.5v5L14.5 17h-5L7 14.5v-5Z\" /></g><path d=\"M12 3.5v2\" stroke-linecap=\"butt\" /><path d=\"M12 18.5v2\" stroke-linecap=\"butt\" /><path d=\"M3.5 12h2\" stroke-linecap=\"butt\" /><path d=\"M18.5 12h2\" stroke-linecap=\"butt\" />",
  "sculpt-pinch": "<g data-part=\"l\"><path d=\"M4 5.5 9.5 10v4L4 18.5\" /></g><g data-part=\"r\"><path d=\"M20 5.5 14.5 10v4L20 18.5\" /></g><path d=\"M12 4.5v15\" stroke-linecap=\"butt\" />",
  "sculpt-flatten": "<g data-part=\"plane\"><path d=\"M4 11.5h16\" /><path d=\"M12 4.5v4.5\" stroke-linecap=\"butt\" /><path d=\"m9.5 7 2.5 2.5L14.5 7\" stroke-linecap=\"butt\" /></g><path d=\"M5 18.5 8 14.5h8l3 4\" />",
  "clay-strips": "<g data-part=\"s1\"><rect x=\"4\" y=\"4.5\" width=\"12.5\" height=\"4.5\" /></g><g data-part=\"s2\"><path d=\"M4.5 12h15\" /></g><g data-part=\"s3\"><rect x=\"7.5\" y=\"15\" width=\"12.5\" height=\"4.5\" /></g>",
  "sculpt-mask": "<path d=\"M8.5 4h7L20 8.5v7L15.5 20h-7L4 15.5v-7Z\" /><g data-part=\"mask\"><path d=\"m6.25 17.75 11.5-11.5\" stroke-linecap=\"butt\" /><path d=\"m10.5 20 9.5-9.5\" stroke-linecap=\"butt\" /></g>",
  "dyntopo": "<path d=\"M4 19 12 4 20 19Z\" /><g data-part=\"sub\"><path d=\"M8 11.5h8\" stroke-linecap=\"butt\" /><path d=\"M8 11.5 12 19 16 11.5\" stroke-linecap=\"butt\" /></g><path d=\"M12 4v15\" stroke-linecap=\"butt\" />",
  "voxel-remesh": "<path d=\"M4 4h8v8h8v8H4Z\" /><path d=\"M12 12v8\" stroke-linecap=\"butt\" /><path d=\"M4 12h8\" stroke-linecap=\"butt\" /><g data-part=\"vox\"><rect x=\"15.25\" y=\"4\" width=\"4.75\" height=\"4.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "uv-unwrap": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><g data-part=\"tile1\"><rect x=\"6.25\" y=\"6.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"tile2\"><rect x=\"14.25\" y=\"14.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "normal-map": "<path d=\"M9.25 14.1 4 16.75 12 20.5 20 16.75 14.75 14.1\" /><g data-part=\"vec\"><path d=\"M12 16V4.5\"  stroke-linecap=\"butt\" /><path d=\"m8.5 8 3.5-3.5L15.5 8\"  stroke-linecap=\"butt\" /></g>",
  "noise-map": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"w1\"><path d=\"m4 9.75 3.25-1.75 3.25 1.75 3.25-1.75 3.25 1.75 3-1.5\" stroke-linecap=\"butt\" /></g><g data-part=\"w2\"><path d=\"m4 14.75 3.25-1.75 3.25 1.75 3.25-1.75 3.25 1.75 3-1.5\"  stroke-linecap=\"butt\" /></g>",
  "bake-texture": "<g data-part=\"mesh\"><path d=\"M12 3 17.5 6.25v4.5L12 14 6.5 10.75v-4.5Z\" /><path d=\"M6.5 6.25 12 9.5l5.5-3.25\" stroke-linecap=\"butt\" /></g><path d=\"M4.5 17.5 12 20.75l7.5-3.25\"  stroke-linecap=\"butt\" /><g data-part=\"rays\"><path d=\"M7.5 14.5v1.5\"  stroke-linecap=\"butt\" /><path d=\"M16.5 14.5v1.5\"  stroke-linecap=\"butt\" /></g>",
  "pack-islands": "<path d=\"M4 7.5V4h3.5\" /><path d=\"M16.5 4H20v3.5\" /><path d=\"M20 16.5V20h-3.5\" /><path d=\"M7.5 20H4v-3.5\" /><rect x=\"6.5\" y=\"7\" width=\"4.5\" height=\"10\" /><g data-part=\"a\"><rect x=\"13.25\" y=\"7\" width=\"4.25\" height=\"5\" /></g><g data-part=\"b\"><rect x=\"13.25\" y=\"14.25\" width=\"4.25\" height=\"2.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "average-islands": "<g data-part=\"l\"><rect x=\"4\" y=\"8\" width=\"6.5\" height=\"8\" /></g><g data-part=\"r\"><rect x=\"13.5\" y=\"8\" width=\"6.5\" height=\"8\" /></g><path d=\"M9 4.5h6\" /><path d=\"M9 19.5h6\" />",
  "uv-seam": "<path d=\"M9 6H4v12h5\" /><path d=\"M15 6h5v12h-5\" /><g data-part=\"seam\"><path d=\"M12 4v3\" stroke-linecap=\"butt\" /><path d=\"M12 10.5v3\" stroke-linecap=\"butt\" /><path d=\"M12 17v3\" stroke-linecap=\"butt\" /></g>",
  "uv-pin": "<g data-part=\"pin\"><path d=\"m13.75 5.25 5 5-3.5 3.5-5-5Z\" /><path d=\"m8.75 7.25 8 8\" stroke-linecap=\"butt\" /><path d=\"m12.75 11.25-7.5 7.5\" stroke-linecap=\"butt\" /></g>",
  "uv-relax": "<g data-part=\"grid\"><path d=\"M5 5.5 12 6.5 19 5.5 18 12 19 18.5 12 17.5 5 18.5 6 12Z\" /><path d=\"M6 12h12\" stroke-linecap=\"butt\" /><path d=\"M12 6.5v11\" stroke-linecap=\"butt\" /></g>",
  "project-view": "<path d=\"M3.5 12 8 6.5h8l4.5 5.5L16 17.5H8Z\" /><g data-part=\"quad\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" /></g>",
  "smart-uv": "<path d=\"M10 4.5H4V20h16v-6\" /><path d=\"M4 12h10\" stroke-linecap=\"butt\" /><path d=\"M10 12v8\" stroke-linecap=\"butt\" /><g data-part=\"star\"><path d=\"M16.5 4v6\" stroke-linecap=\"butt\" /><path d=\"M13.5 7h6\" stroke-linecap=\"butt\" /></g>",
  "checker-map": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"a\"><rect x=\"5.5\" y=\"5.5\" width=\"6\" height=\"6\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"b\"><rect x=\"12.5\" y=\"12.5\" width=\"6\" height=\"6\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "shader-node": "<path d=\"M9 5h6l4 4v6l-4 4H9l-4-4V9Z\" /><g data-part=\"spec\"><path d=\"M9 10 11 8h1.5\" /></g><path d=\"M2.5 12H5\" stroke-linecap=\"butt\" /><path d=\"M19 12h2.5\" stroke-linecap=\"butt\" /><g data-part=\"orb\"><rect x=\"13.25\" y=\"13.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "base-color": "<g data-part=\"drop\"><path d=\"M12 3.75 18 12v4.5L14.5 20h-5L6 16.5V12Z\" /><path d=\"M9.5 14.5 12 17\" /></g>",
  "roughness": "<path d=\"M4 18.5h16\" /><path d=\"m4 14.5 2.75-3 2.5 2.5 2.75-3.5 2.75 3.5 2.5-2.5 2.75 3\" /><g data-part=\"rays\"><path d=\"M12 4.5v3\" stroke-linecap=\"butt\" /><path d=\"m7.5 6 1.5 2\" stroke-linecap=\"butt\" /><path d=\"m16.5 6-1.5 2\" stroke-linecap=\"butt\" /></g>",
  "metalness": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"sheen\"><path d=\"M8.5 19.5 19.5 8.5\" stroke-linecap=\"butt\" /><path d=\"M4.5 15.5 15.5 4.5\" stroke-linecap=\"butt\" /></g>",
  "emission": "<rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" /><g data-part=\"rays\"><path d=\"M12 3.5v2\" stroke-linecap=\"butt\" /><path d=\"M12 18.5v2\" stroke-linecap=\"butt\" /><path d=\"M3.5 12h2\" stroke-linecap=\"butt\" /><path d=\"M18.5 12h2\" stroke-linecap=\"butt\" /><path d=\"m6 6 1.4 1.4\" stroke-linecap=\"butt\" /><path d=\"m16.6 16.6 1.4 1.4\" stroke-linecap=\"butt\" /><path d=\"m18 6-1.4 1.4\" stroke-linecap=\"butt\" /><path d=\"m7.4 16.6-1.4 1.4\" stroke-linecap=\"butt\" /></g>",
  "opacity": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"split\"><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><rect x=\"14.25\" y=\"6.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"14.25\" y=\"14.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "node-mix": "<g data-part=\"a\"><rect x=\"4\" y=\"6.75\" width=\"10.5\" height=\"10.5\" /></g><g data-part=\"b\"><rect x=\"9.5\" y=\"6.75\" width=\"10.5\" height=\"10.5\" /></g>",
  "node-add": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"op\"><path d=\"M12 8.25v7.5\" stroke-linecap=\"butt\" /><path d=\"M8.25 12h7.5\" stroke-linecap=\"butt\" /></g>",
  "node-multiply": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"op\"><path d=\"m9 9 6 6\" stroke-linecap=\"butt\" /><path d=\"m15 9-6 6\" stroke-linecap=\"butt\" /></g>",
  "image-texture": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"m4.5 16.5 4.75-4.75 3.5 3.5 2.5-2.5 4.25 4.25\" stroke-linecap=\"butt\" /><g data-part=\"sun\"><rect x=\"7.75\" y=\"7.5\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "gradient": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"9.5\" /><rect x=\"4\" y=\"4.5\" width=\"5.5\" height=\"9.5\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"mid\"><path d=\"M13.5 4.5V14\" stroke-linecap=\"butt\" /></g><rect x=\"5\" y=\"16.75\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"stop\"><rect x=\"16\" y=\"16.75\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M8.5 18.25h7\" stroke-linecap=\"butt\" />",
  "voronoi": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"cells\"><path d=\"M11.5 4 9.5 11.5 4 13.5\" stroke-linecap=\"butt\" /><path d=\"M9.5 11.5 15 14.5 20 11\" stroke-linecap=\"butt\" /><path d=\"M15 14.5 13 20\" stroke-linecap=\"butt\" /></g>",
  "musgrave": "<g data-part=\"peaks\"><path d=\"M3.5 18.5 7 12l2.5 3.5L13 6l3 7.5 2-2.5 2.5 7.5\" /></g><path d=\"M3.5 18.5h17\" />",
  "ambient-occlusion": "<path d=\"M5 4v15h15\" /><g data-part=\"r1\"><path d=\"M5 13h3.5L11 15.5V19\" stroke-linecap=\"butt\" /></g><g data-part=\"r2\"><path d=\"M5 8.5h5.5L15.5 13.5V19\" stroke-linecap=\"butt\" /></g>",
  "displacement": "<path d=\"M3.5 18.5h17\" /><g data-part=\"ridge\"><path d=\"M3.5 15.5h3L10 9h4l3.5 6.5h3\" /></g><g data-part=\"vec\"><path d=\"M12 3.5v4\" stroke-linecap=\"butt\" /><path d=\"m9.5 5.5 2.5-2 2.5 2\" stroke-linecap=\"butt\" /></g>",
  "transmission": "<rect x=\"9\" y=\"4\" width=\"6\" height=\"16\" /><g data-part=\"ray\"><path d=\"M3.5 8.5 9 10.5\" stroke-linecap=\"butt\" /><path d=\"M9 10.5 15 13.5\" stroke-linecap=\"butt\" /><path d=\"M15 13.5 20.5 15.5\" stroke-linecap=\"butt\" /></g>",
  "subsurface": "<path d=\"M3.5 10h17\" /><path d=\"M5.5 4.5 10.5 10\" stroke-linecap=\"butt\" /><g data-part=\"glow\"><path d=\"M10.5 10 7 19\" stroke-linecap=\"butt\" /><path d=\"M10.5 10 13 19\" stroke-linecap=\"butt\" /><path d=\"M10.5 10 18 16.5\" stroke-linecap=\"butt\" /></g>",
  "clearcoat": "<path d=\"M4 18.5V15l4-4h8l4 4v3.5Z\" /><g data-part=\"coat\"><path d=\"M6.5 7.5 12 5l5.5 2.5\" /></g>",
  "anisotropy": "<path d=\"M8.5 4h7L20 8.5v7L15.5 20h-7L4 15.5v-7Z\" /><g data-part=\"bowtie\"><path d=\"m7.5 11.5 4-4\" stroke-linecap=\"butt\" /><path d=\"m7.25 16.75 9.5-9.5\" stroke-linecap=\"butt\" /><path d=\"m12.5 16.5 4-4\" stroke-linecap=\"butt\" /></g>",
  "material-preview": "<g data-part=\"sphere\"><path d=\"M8.5 4h7L20 8.5v7L15.5 20h-7L4 15.5v-7Z\" /><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><path d=\"M12 9h7\" stroke-linecap=\"butt\" /><path d=\"M12 15h7\" stroke-linecap=\"butt\" /><rect x=\"7\" y=\"8.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "area-light": "<path d=\"M4 5.5h16l-2 5H6Z\" /><g data-part=\"l\"><path d=\"M7.5 14.5 6 19.5\"  /></g><g data-part=\"c\"><path d=\"M12 14.5v5.5\"  /></g><g data-part=\"r\"><path d=\"M16.5 14.5 18 19.5\"  /></g>",
  "spot-light": "<g data-part=\"beam\"><path d=\"M8.5 3.5h7l-2 5h-3Z\" /><path d=\"M10 8.5 4.5 19.5\"  stroke-linecap=\"butt\" /><path d=\"M14 8.5 19.5 19.5\"  stroke-linecap=\"butt\" /></g><g data-part=\"pool\"><path d=\"M4 19.5h16\" /></g>",
  "hdri-dome": "<path d=\"M3 18v-4.5L7.5 9h9l4.5 4.5V18Z\" /><g data-part=\"sun\"><rect x=\"10.1\" y=\"11.6\" width=\"3.8\" height=\"3.8\"  /></g><g data-part=\"ray\"><path d=\"M12 4v2.25\" /></g>",
  "render-region": "<g data-part=\"frame\"><path d=\"M3.5 8V3.5H8\" /><path d=\"M16 3.5h4.5V8\" /><path d=\"M20.5 16v4.5H16\" /><path d=\"M8 20.5H3.5V16\" /></g><g data-part=\"tile\"><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\"  /></g>",
  "denoiser": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M4.5 19.5 19.5 4.5\"  stroke-linecap=\"butt\" /><g data-part=\"d1\"><rect x=\"6.75\" y=\"6.75\" width=\"2.25\" height=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"d2\"><rect x=\"10.5\" y=\"6.75\" width=\"2.25\" height=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"d3\"><rect x=\"6.75\" y=\"10.5\" width=\"2.25\" height=\"2.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "point-light": "<g data-part=\"bulb\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M6 8.5V6h2.5M15.5 6H18v2.5M18 15.5V18h-2.5M8.5 18H6v-2.5\" /><path d=\"M12 3v1.25\" stroke-linecap=\"butt\" /><path d=\"M12 19.75V21\" stroke-linecap=\"butt\" /><path d=\"M3 12h1.25\" stroke-linecap=\"butt\" /><path d=\"M19.75 12H21\" stroke-linecap=\"butt\" />",
  "sun-light": "<rect x=\"5.25\" y=\"5.25\" width=\"6.5\" height=\"6.5\" /><g data-part=\"rays\"><path d=\"m14.5 9.5 5 5\" stroke-linecap=\"butt\" /><path d=\"m11.5 13 5 5\" stroke-linecap=\"butt\" /><path d=\"m8 15.5 4.5 4.5\" stroke-linecap=\"butt\" /></g>",
  "ies-light": "<path d=\"M7.5 4.5h9\" /><g data-part=\"lobe\"><path d=\"M12 4.5 7 11.5 12 20l5-8.5Z\" /><path d=\"M12 9v6\" stroke-linecap=\"butt\" /></g>",
  "portal-light": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"ray\"><path d=\"M4 12h11\" stroke-linecap=\"butt\" /><path d=\"m12 9 3 3-3 3\" stroke-linecap=\"butt\" /></g>",
  "light-group": "<g data-part=\"bulbs\"><rect x=\"5\" y=\"5.5\" width=\"6\" height=\"6\" /><rect x=\"13\" y=\"5.5\" width=\"6\" height=\"6\" /></g><path d=\"M4.5 18.5h15\" /><path d=\"M8 14.5v4\" stroke-linecap=\"butt\" /><path d=\"M16 14.5v4\" stroke-linecap=\"butt\" />",
  "volume-scatter": "<path d=\"M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4\" /><g data-part=\"p1\"><rect x=\"7.75\" y=\"8.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p2\"><rect x=\"13.25\" y=\"7.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p3\"><rect x=\"10.5\" y=\"13\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "fog-atmosphere": "<g data-part=\"l1\"><path d=\"m4 7.5 4-2 4 2 4-2 4 2\" /></g><g data-part=\"l2\"><path d=\"m4 12.5 4-2 4 2 4-2 4 2\" /></g><path d=\"M6 17.5h12\" />",
  "caustics": "<path d=\"m4 6 4-1.75 4 1.75 4-1.75 4 1.75\" /><path d=\"M6.5 9.5 12 18.5l5.5-9\" stroke-linecap=\"butt\" /><path d=\"M6.5 19h11\" /><g data-part=\"focus\"><rect x=\"10.5\" y=\"17.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "motion-blur": "<g data-part=\"obj\"><rect x=\"10\" y=\"6.75\" width=\"10.25\" height=\"10.25\" /></g><g data-part=\"trails\"><path d=\"M3.5 7.5h5.5\" /><path d=\"M2.75 12h4.75\" /><path d=\"M4 16.5h5\" /></g>",
  "depth-pass": "<g data-part=\"near\"><path d=\"M5.5 7 12 4.5 18.5 7 12 9.5Z\" stroke-linejoin=\"bevel\" /></g><path d=\"M5.5 12 12 14.5 18.5 12\" stroke-linecap=\"butt\" /><g data-part=\"far\"><path d=\"M5.5 17 12 19.5 18.5 17\" stroke-linecap=\"butt\" /></g>",
  "normal-pass": "<path d=\"M4 15.5 12 11.5l8 4-8 4Z\" stroke-linejoin=\"bevel\" /><g data-part=\"axes\"><path d=\"M12 15.5V4.5\" stroke-linecap=\"butt\" /><path d=\"m9 7.5 3-3 3 3\" stroke-linejoin=\"bevel\" /></g>",
  "cryptomatte": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><path d=\"M12 4v8\" stroke-linecap=\"butt\" /><path d=\"M9.5 12v8\" stroke-linecap=\"butt\" /><g data-part=\"id\"><rect x=\"13.5\" y=\"14\" width=\"4.5\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "render-samples": "<rect x=\"4\" y=\"4\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"10.5\" y=\"4\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17\" y=\"4\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"4\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"core\"><rect x=\"9.75\" y=\"9.75\" width=\"4.5\" height=\"4.5\" fill=\"currentColor\" stroke=\"none\" /></g><rect x=\"17\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"4\" y=\"17\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"10.5\" y=\"17\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"17\" y=\"17\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" />",
  "adaptive-sampling": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"cluster\"><rect x=\"6.75\" y=\"7.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"11.25\" y=\"7.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"6.75\" y=\"11.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g><rect x=\"14.75\" y=\"14.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "denoise-quality": "<path d=\"M10.5 4.5H4V20h16v-6.5\" /><path d=\"M12 6.5V18\" stroke-linecap=\"butt\" /><rect x=\"6.6\" y=\"8.1\" width=\"2.3\" height=\"2.3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"7.6\" y=\"11.85\" width=\"2.3\" height=\"2.3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"6.6\" y=\"15.1\" width=\"2.3\" height=\"2.3\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"star\"><path d=\"M17 4v5.5\" stroke-linecap=\"butt\" /><path d=\"M14.25 6.75h5.5\" stroke-linecap=\"butt\" /></g>",
  "render-settings": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"10\" /><g data-part=\"spark\"><path d=\"M12 7.5v4\" stroke-linecap=\"butt\" /><path d=\"M10 9.5h4\" stroke-linecap=\"butt\" /></g><path d=\"M4 18.5h16\" /><g data-part=\"knob\"><rect x=\"12.75\" y=\"16.75\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "output-image": "<path d=\"M7.5 16H4V4h16v12h-3.5\" /><g data-part=\"arrow\"><path d=\"M12 10.5V19.5\" stroke-linecap=\"butt\" /><path d=\"m9 16.5 3 3 3-3\" stroke-linejoin=\"bevel\" /></g><rect x=\"6.75\" y=\"7\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "rendered-view": "<g data-part=\"orb\"><path d=\"M8.5 4h7L20 8.5v7L15.5 20h-7L4 15.5v-7Z\" /><path d=\"M12 4H8.5L4 8.5v7L8.5 20H12l-3.5-4.5v-7Z\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"14.25\" y=\"7.25\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "render-queue": "<path d=\"M4 6.5h11\" /><path d=\"M4 12h9\" /><path d=\"M4 17.5h11\" /><g data-part=\"play\"><path d=\"m16.5 9.5 4 2.5-4 2.5Z\" /></g>",
  "aperture": "<path d=\"M8.75 3.75h6.5l5 5v6.5l-5 5h-6.5l-5-5v-6.5Z\" /><g data-part=\"hole\"><path d=\"M10.25 9.25h3.5l1.5 2.75-1.5 2.75h-3.5L8.75 12Z\"  /></g><g data-part=\"blades\"><path d=\"M12 3.75 13.75 9.25\" stroke-linecap=\"butt\" /><path d=\"M20.25 12 14.75 13.75\" stroke-linecap=\"butt\" /><path d=\"M12 20.25 10.25 14.75\" stroke-linecap=\"butt\" /><path d=\"M3.75 12 9.25 10.25\" stroke-linecap=\"butt\" /></g>",
  "depth-of-field": "<g data-part=\"bokeh\"><rect x=\"3\" y=\"9.75\" width=\"4.5\" height=\"4.5\" /><rect x=\"16.5\" y=\"9.75\" width=\"4.5\" height=\"4.5\" /></g><g data-part=\"plane\"><path d=\"M12 3.5v17\" /><rect x=\"9.75\" y=\"9.75\" width=\"4.5\" height=\"4.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "camera": "<rect x=\"3.5\" y=\"6.5\" width=\"12\" height=\"11\" /><g data-part=\"lens\"><path d=\"m15.5 10 5-2.5v9l-5-2.5\" stroke-linecap=\"butt\" /></g>",
  "ortho-persp": "<g data-part=\"grid\"><path d=\"M4 5.5h16L17 18.5H7Z\" /><path d=\"M12 5.5v13\" stroke-linecap=\"butt\" /><path d=\"M5.5 12h13\" stroke-linecap=\"butt\" /></g>",
  "camera-view": "<g data-part=\"frame\"><path d=\"M3.5 8.5V4h5\" /><path d=\"M15.5 4h5v4.5\" /><path d=\"M20.5 15.5V20h-5\" /><path d=\"M8.5 20h-5v-4.5\" /></g><g data-part=\"lens\"><rect x=\"9\" y=\"9\" width=\"6\" height=\"6\" /></g>",
  "focal-length": "<g data-part=\"fov\"><path d=\"M5 5h14l-7 9Z\" stroke-linejoin=\"bevel\" /></g><path d=\"M5 18.5h14\" stroke-linecap=\"butt\" /><path d=\"M5 16.5v4\" stroke-linecap=\"butt\" /><path d=\"M19 16.5v4\" stroke-linecap=\"butt\" /><rect x=\"10.75\" y=\"12.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "focus-distance": "<path d=\"M4 12h16\" stroke-linecap=\"butt\" /><path d=\"M6.5 9.5 4 12l2.5 2.5\" stroke-linecap=\"butt\" /><path d=\"M17.5 9.5 20 12l-2.5 2.5\" stroke-linecap=\"butt\" /><g data-part=\"plane\"><path d=\"M12 5.5v13\" stroke-linecap=\"butt\" /></g>",
  "sensor-size": "<rect x=\"4\" y=\"6\" width=\"16\" height=\"12\" /><g data-part=\"crop\"><rect x=\"8.5\" y=\"9\" width=\"7\" height=\"6\" /></g>",
  "safe-frame": "<path d=\"M3.5 8.5v-4H8M16 4.5h4.5v4M20.5 15.5v4H16M8 19.5H3.5v-4\" /><g data-part=\"inner\"><rect x=\"7.5\" y=\"8.5\" width=\"9\" height=\"7\" /></g>",
  "comp-guides": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M14.5 4v16\" stroke-linecap=\"butt\" /><path d=\"M4 9.5h16\" stroke-linecap=\"butt\" /><g data-part=\"thirds\"><rect x=\"12.5\" y=\"7.5\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "camera-track": "<path d=\"M4 7.5V4h3.5M16.5 4H20v3.5M20 16.5V20h-3.5M7.5 20H4v-3.5\" /><g data-part=\"path\"><path d=\"M7.25 15.75 11.75 10l5 3.25\" stroke-linecap=\"butt\" /><rect x=\"5.75\" y=\"14.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"10.25\" y=\"8.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"15.25\" y=\"11.75\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "ortho-views": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><path d=\"M12 4v16\" stroke-linecap=\"butt\" /><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><g data-part=\"active\"><rect x=\"6.75\" y=\"6.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "local-view": "<path d=\"M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4\" /><g data-part=\"obj\"><path d=\"M12 7.5 16 9.75v4.5L12 16.5 8 14.25v-4.5Z\" /></g>",
  "isolate": "<g data-part=\"frame\"><path d=\"M4 8.5V4h4.5\" /><path d=\"M15.5 4H20v4.5\" /><path d=\"M20 15.5V20h-4.5\" /><path d=\"M8.5 20H4v-4.5\" /></g><rect x=\"8.75\" y=\"8.75\" width=\"6.5\" height=\"6.5\" fill=\"currentColor\" stroke=\"none\" />",
  "xray-mode": "<rect x=\"4\" y=\"4\" width=\"11\" height=\"11\" /><g data-part=\"back\"><path d=\"M17.5 9H20v3.5M20 16.5V20h-3.5M12.5 20H9v-2.5\" /></g>",
  "overlays": "<rect x=\"4.5\" y=\"4.5\" width=\"10.5\" height=\"10.5\" /><g data-part=\"hud\"><rect x=\"9.5\" y=\"9.5\" width=\"10.5\" height=\"10.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "orbit-view": "<path d=\"M12 4.25 16.5 6.75v4.75L12 14l-4.5-2.5V6.75Z\" /><path d=\"M5 12.25 3.25 14v2L7.5 18.5h9l4.25-2.5v-2L19 12.25\" /><g data-part=\"arrow\"><path d=\"m10.75 16.25 2.5 2.25-2.5 2.25\" stroke-linecap=\"butt\" /></g>",
  "pan-hand": "<g data-part=\"hand\"><path d=\"M18.25 11V7.25h-3V11\" stroke-linecap=\"butt\" /><path d=\"M15.25 10V5h-3v6\" stroke-linecap=\"butt\" /><path d=\"M12.25 10V6.25h-3V14\" stroke-linecap=\"butt\" /><path d=\"M9.25 14 7.25 12l-2 2 4 6h5.5l3.5-3.5V11\" /></g>",
  "frame-selected": "<g data-part=\"obj\"><rect x=\"9.25\" y=\"9.25\" width=\"5.5\" height=\"5.5\" /></g><path d=\"m16 8 3.5-3.5\" stroke-linecap=\"butt\" /><path d=\"M15.75 4.5H19.5v3.75\" /><path d=\"m8 16-3.5 3.5\" stroke-linecap=\"butt\" /><path d=\"M8.25 19.5H4.5v-3.75\" /><path d=\"M4.5 8V4.5H8\" /><path d=\"M19.5 16v3.5H16\" />",
  "split-viewport": "<rect x=\"3.5\" y=\"4.5\" width=\"17\" height=\"15\" /><path d=\"M12 4.5v15\" stroke-linecap=\"butt\" /><g data-part=\"l\"><path d=\"M8.5 10 6.5 12l2 2\" stroke-linecap=\"butt\" /></g><g data-part=\"r\"><path d=\"m15.5 10 2 2-2 2\" stroke-linecap=\"butt\" /></g>",
  "keyframe": "<path d=\"M2.75 12H6.5\" stroke-linecap=\"butt\" /><path d=\"M17.5 12h3.75\" stroke-linecap=\"butt\" /><g data-part=\"gem\"><path d=\"M12 3.75 17.75 12 12 20.25 6.25 12Z\"  /><rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "graph-editor": "<path d=\"M5.25 19.25 8.5 10.5 13.5 6h6.25\" stroke-linecap=\"butt\" /><g data-part=\"stem\"><path d=\"M5.25 19.25V9\" stroke-linecap=\"butt\" /></g><g data-part=\"handle\"><rect x=\"3.5\" y=\"4.75\" width=\"3.5\" height=\"3.5\" /></g><rect x=\"18\" y=\"4.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M10.25 19.25h9.5\" />",
  "timeline": "<path d=\"M3.5 7h17\" /><g data-part=\"head\"><path d=\"M9.5 4.5v15\" stroke-linecap=\"butt\" /></g><rect x=\"3.5\" y=\"11\" width=\"10\" height=\"3.25\" /><rect x=\"11.5\" y=\"16.5\" width=\"9\" height=\"3.25\" />",
  "dope-sheet": "<path d=\"M3.5 7.5h17\" /><path d=\"M3.5 12.5h17\" /><path d=\"M3.5 17.5h17\" /><g data-part=\"k1\"><path d=\"m8 5.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k2\"><path d=\"m15 10.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k3\"><path d=\"m11 15.5 2 2-2 2-2-2Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "armature": "<rect x=\"4.75\" y=\"14.75\" width=\"4.5\" height=\"4.5\" /><g data-part=\"bone\"><rect x=\"15\" y=\"5\" width=\"4\" height=\"4\" /><path d=\"m8.5 14.5 6.5-5.5\" stroke-linecap=\"butt\" /><path d=\"m9.5 15.5 5.5-6.5\" stroke-linecap=\"butt\" /></g>",
  "pose-mode": "<rect x=\"10\" y=\"3.5\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arms\"><path d=\"M5.5 11.5 9.5 10.5h5L18.5 8\" /></g><path d=\"M12 10.5v4.5\" stroke-linecap=\"butt\" /><path d=\"m8.5 20.5 2-5.5h3l2 5.5\" stroke-linecap=\"butt\" />",
  "rig-ik": "<rect x=\"3.75\" y=\"15.25\" width=\"3.5\" height=\"3.5\" /><rect x=\"9.25\" y=\"6.75\" width=\"3.5\" height=\"3.5\" /><g data-part=\"goal\"><rect x=\"16.5\" y=\"12.5\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M18.5 5.5v5.5\" stroke-linecap=\"butt\" /><path d=\"m16.5 9 2 2 2-2\" stroke-linecap=\"butt\" /></g><path d=\"m6.5 15 3.5-5\" stroke-linecap=\"butt\" /><path d=\"m12.75 9.75 4 3.25\" stroke-linecap=\"butt\" />",
  "rig-fk": "<rect x=\"3.5\" y=\"16\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"chain\"><rect x=\"10.25\" y=\"10.25\" width=\"3.5\" height=\"3.5\" /><rect x=\"16.75\" y=\"4.25\" width=\"3.5\" height=\"3.5\" /><path d=\"m7.5 16 3-3\" stroke-linecap=\"butt\" /><path d=\"m13.75 10.25 3-3\" stroke-linecap=\"butt\" /></g><path d=\"M4.5 12.5 7 9l2.5-1\" />",
  "pole-target": "<path d=\"M4.5 19 10 12 4.5 5\" /><rect x=\"8.5\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12.75 12h1.75\" stroke-linecap=\"butt\" /><g data-part=\"pole\"><path d=\"m18.25 9 2.75 3-2.75 3-2.75-3Z\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "constraint": "<g data-part=\"a\"><path d=\"M10.5 12.5 8.5 10.5 14.5 4.5 19.5 9.5 17.75 11.25\" stroke-linecap=\"butt\" /></g><g data-part=\"b\"><path d=\"M13.5 11.5 15.5 13.5 9.5 19.5 4.5 14.5 6.25 12.75\" stroke-linecap=\"butt\" /></g>",
  "driver": "<g data-part=\"bolt\"><path d=\"M13.5 4 6 13h5.5l-1 7L18 11h-5.5Z\" stroke-linejoin=\"bevel\" /></g>",
  "shape-key": "<g data-part=\"a\"><path d=\"M5.5 8h4l2 2v4l-2 2h-4l-2-2v-4Z\" /></g><g data-part=\"b\"><rect x=\"13\" y=\"8\" width=\"7.5\" height=\"8\" /></g><path d=\"M9 5.5 12 4l3 1.5\" /><path d=\"M15 18.5 12 20l-3-1.5\" />",
  "nla-tracks": "<g data-part=\"s1\"><rect x=\"3.5\" y=\"4.5\" width=\"11\" height=\"4\" /></g><g data-part=\"s2\"><rect x=\"9.5\" y=\"10\" width=\"11\" height=\"4\" /></g><g data-part=\"s3\"><rect x=\"5\" y=\"15.5\" width=\"11\" height=\"4\" /></g>",
  "bake-anim": "<path d=\"M4 17.5h16\" /><path d=\"M6 15l2.5 2.5L6 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12 15l2.5 2.5L12 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M18 15l2.5 2.5L18 20l-2.5-2.5Z\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arrow\"><path d=\"M12 4v8\" stroke-linecap=\"butt\" /><path d=\"m9 9 3 3 3-3\" stroke-linecap=\"butt\" /></g>",
  "pose-library": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"pose\"><rect x=\"10.25\" y=\"7.25\" width=\"3.5\" height=\"3.5\" /><path d=\"M8.5 13h7\" stroke-linecap=\"butt\" /><path d=\"M12 13v3.5\" stroke-linecap=\"butt\" /></g>",
  "mirror-pose": "<path d=\"M12 3.5v3M12 10.5v3M12 17.5v3\" stroke-linecap=\"butt\" /><g data-part=\"l\"><path d=\"M4 16.5 8 11 4.5 7.5\" /></g><g data-part=\"r\"><path d=\"M20 16.5 16 11l3.5-3.5\" /></g>",
  "particles": "<path d=\"M3.5 11.25 12.75 20.5H3.5Z\" /><g data-part=\"p1\"><rect x=\"12\" y=\"8.75\" width=\"3.25\" height=\"3.25\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p4\"><rect x=\"17.25\" y=\"3.5\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p2\"><rect x=\"9.75\" y=\"4\" width=\"2.75\" height=\"2.75\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"p3\"><rect x=\"17.25\" y=\"11.5\" width=\"2.75\" height=\"2.75\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "track-matte": "<rect x=\"3.5\" y=\"4\" width=\"12.5\" height=\"11.5\" /><g data-part=\"back\"><path d=\"M8 15.5V20h12.5V9.5H16\"  stroke-linecap=\"butt\" /></g><g data-part=\"hole\"><rect x=\"8\" y=\"8\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "onion-skin": "<g data-part=\"far\"><path d=\"m7.75 6.75-4.25 5.25 4.25 5.25\" /></g><g data-part=\"mid\"><path d=\"m11.75 6.25-4.5 5.75 4.5 5.75\" /></g><path d=\"M15.25 6.5 20.5 12l-5.25 5.5L10 12Z\" />",
  "rigid-body": "<g data-part=\"cube\"><path d=\"m11.5 4 6.5 3.25-3.25 6.5-6.5-3.25Z\" /></g><path d=\"M4 19.5h16\" /><path d=\"m14.5 15.5 2 2.5\" stroke-linecap=\"butt\" />",
  "cloth": "<g data-part=\"cloth\"><path d=\"M6 5h12l2 13.5-4-1.5-4 1.5-4-1.5-4 1.5Z\" stroke-linejoin=\"bevel\" /><path d=\"M10 8.5 9.5 16\" stroke-linecap=\"butt\" /><path d=\"M14 8.5 14.5 16\" stroke-linecap=\"butt\" /></g>",
  "fluid": "<path d=\"m3.5 18.5 2.75-1.75 3 1.75 2.75-1.75 3 1.75 2.75-1.75 2.75 1.75\" stroke-linejoin=\"bevel\" /><g data-part=\"drop\"><path d=\"M12 4.25 16 9.5v2.75L14 14.75h-4L8 12.25V9.5Z\" stroke-linejoin=\"bevel\" /></g>",
  "smoke-fire": "<path d=\"M12 20H8L5 16.75V12.5l2.5-4.25.5 2.25 3.5-3.25.5-3.5L17 8.5l2 4.5v3.75L16 20Z\" stroke-linejoin=\"bevel\" /><g data-part=\"inner\"><path d=\"M12 16.5h-1.25L9.5 14.75v-1.25L12 10.5l2.5 3v1.25L13.25 16.5Z\" stroke-linejoin=\"bevel\" /></g>",
  "force-field": "<rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"7\" y=\"7\" width=\"10\" height=\"10\" /><g data-part=\"outer\"><path d=\"M3.5 12V7L7 3.5h8\" /><path d=\"M20.5 12v5L17 20.5H9\" /></g>",
  "collision": "<path d=\"M4 19h16\" /><g data-part=\"bounce\"><path d=\"m5 5.5 7 9 7-9\" stroke-linecap=\"butt\" /><path d=\"M15.5 5.5H19V9\" /></g>",
  "sim-cache": "<g data-part=\"top\"><rect x=\"4.5\" y=\"4.5\" width=\"15\" height=\"4.5\" /></g><path d=\"M4.5 9v10.5h15V9\" /><path d=\"M4.5 14h15\" stroke-linecap=\"butt\" />",
  "bake-sim": "<rect x=\"4.5\" y=\"15\" width=\"15\" height=\"5\" /><g data-part=\"arrow\"><path d=\"M12 4v8.25\" stroke-linecap=\"butt\" /><path d=\"m8.5 9 3.5 3.5 3.5-3.5\" stroke-linecap=\"butt\" /></g>",
  "glare": "<g data-part=\"star\"><path d=\"M12 3v18\" stroke-linecap=\"butt\" /><path d=\"M3 12h18\" stroke-linecap=\"butt\" /><path d=\"m7 7 10 10\" stroke-linecap=\"butt\" /><path d=\"m17 7-10 10\" stroke-linecap=\"butt\" /></g><rect x=\"10\" y=\"10\" width=\"4\" height=\"4\" fill=\"currentColor\" stroke=\"none\" />",
  "defocus": "<g data-part=\"outer\"><path d=\"M8.5 4h7M20 8.5v7M15.5 20h-7M4 15.5v-7\" /></g><rect x=\"8.5\" y=\"8.5\" width=\"7\" height=\"7\" />",
  "vector-blur": "<g data-part=\"v1\"><path d=\"M4 7h12\" stroke-linecap=\"butt\" /><path d=\"m13.5 4.5 2.5 2.5-2.5 2.5\" stroke-linecap=\"butt\" /></g><g data-part=\"v2\"><path d=\"M4 12h16\" stroke-linecap=\"butt\" /><path d=\"m17.5 9.5 2.5 2.5-2.5 2.5\" stroke-linecap=\"butt\" /></g><g data-part=\"v3\"><path d=\"M4 17h12\" stroke-linecap=\"butt\" /><path d=\"m13.5 14.5 2.5 2.5-2.5 2.5\" stroke-linecap=\"butt\" /></g>",
  "chroma-key": "<path d=\"M11 4H4v16h16v-7\" /><g data-part=\"subj\"><rect x=\"9\" y=\"9\" width=\"4\" height=\"4\" /><path d=\"M7.5 20 9 16h4l1.5 4\" stroke-linecap=\"butt\" /></g><g data-part=\"key\"><path d=\"M17.5 4v5\" stroke-linecap=\"butt\" /><path d=\"M15 6.5h5\" stroke-linecap=\"butt\" /></g>",
  "vfx-tracker": "<g data-part=\"box\"><rect x=\"4.5\" y=\"4.5\" width=\"15\" height=\"15\" /></g><path d=\"M12 2.75v4\" stroke-linecap=\"butt\" /><path d=\"M12 17.25v4\" stroke-linecap=\"butt\" /><path d=\"M2.75 12h4\" stroke-linecap=\"butt\" /><path d=\"M17.25 12h4\" stroke-linecap=\"butt\" /><rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "stabilize": "<g data-part=\"frame\"><rect x=\"5\" y=\"5\" width=\"14\" height=\"14\" /><path d=\"M9.5 12h5\" stroke-linecap=\"butt\" /><path d=\"M12 9.5v5\" stroke-linecap=\"butt\" /></g><path d=\"M3 10V5h1.5\" /><path d=\"M21 14v5h-1.5\" />",
  "roto": "<path d=\"M5.5 14 4.75 9.25 11.25 5.75\" stroke-linecap=\"butt\" /><path d=\"M14.75 6 19.25 8.5v3\" stroke-linecap=\"butt\" /><path d=\"M17.5 15.25 14.75 18.75H9.5l-1.75-1.5\" stroke-linecap=\"butt\" /><g data-part=\"pts\"><rect x=\"4.25\" y=\"14.25\" width=\"3.5\" height=\"3.5\" /><rect x=\"11.25\" y=\"3.75\" width=\"3.5\" height=\"3.5\" /><rect x=\"17.25\" y=\"11.75\" width=\"3.5\" height=\"3.5\" /></g>",
  "premultiply": "<rect x=\"4\" y=\"4\" width=\"16\" height=\"16\" /><g data-part=\"core\"><rect x=\"8.75\" y=\"8.75\" width=\"6.5\" height=\"6.5\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M4 12h2.75\" stroke-linecap=\"butt\" /><path d=\"M17.25 12H20\" stroke-linecap=\"butt\" />",
  "alpha-over": "<g data-part=\"fg\"><rect x=\"4\" y=\"4\" width=\"11\" height=\"11\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M15 9h5v11H9v-5\" />",
  "curves-tone": "<path d=\"M4 4v16h16\" /><path d=\"M6 17.5 9.5 16.25 15.5 7.75 19 6.5\"  stroke-linecap=\"butt\" /><g data-part=\"knot\"><rect x=\"11\" y=\"10.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "color-wheels": "<g data-part=\"top\"><path d=\"M10.5 3.75h3l2.25 2.25v3l-2.25 2.25h-3L8.25 9V6Z\"  /></g><g data-part=\"bl\"><path d=\"M6 12.25h3l2.25 2.25v3L9 19.75H6L3.75 17.5v-3Z\" /></g><g data-part=\"br\"><path d=\"M15 12.25h3l2.25 2.25v3L18 19.75h-3l-2.25-2.25v-3Z\" /></g>",
  "razor-blade": "<g data-part=\"l\"><path d=\"M8.5 7.5h-5v9h5\" /></g><g data-part=\"r\"><path d=\"M15.5 7.5h5v9h-5\" /></g><path d=\"M12 3v18\"  />",
  "ripple-trim": "<path d=\"M8.5 5.5h-5v13h5\" /><g data-part=\"trim\"><path d=\"M12 4.5v15\"  /><path d=\"m16.5 8.5 3.5 3.5-3.5 3.5\"  /><path d=\"M12 12h7.5\"  stroke-linecap=\"butt\" /></g>",
  "playhead": "<g data-part=\"cti\"><path d=\"M6.75 3.5h10.5v4.5L12 12.5 6.75 8Z\" /><path d=\"M12 12.5v8\" stroke-linecap=\"butt\" /></g><path d=\"M3.25 16.5h5\" /><path d=\"M15.75 16.5h5\" />",
  "waveform": "<g data-part=\"b1\"><path d=\"M4 9.5v5\" /></g><g data-part=\"b2\"><path d=\"M8 6v12\" /></g><g data-part=\"b3\"><path d=\"M12 3.5v17\"  /></g><g data-part=\"b4\"><path d=\"M16 6.5v11\"  /></g><g data-part=\"b5\"><path d=\"M20 9.5v5\" /></g>",
  "transition": "<rect x=\"3.5\" y=\"5.5\" width=\"17\" height=\"13\" /><g data-part=\"x\"><path d=\"m7.5 18.5 9-13\" stroke-linecap=\"butt\" /><path d=\"m7.5 5.5 9 13\" stroke-linecap=\"butt\" /></g>",
  "speed-remap": "<path d=\"M6.25 18 4 15V9.5L8.5 5h7L20 9.5V15l-2.25 3\" /><g data-part=\"needle\"><path d=\"m12 13 4.5-4.5\" stroke-linecap=\"butt\" /></g><rect x=\"10.5\" y=\"11.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><path d=\"m7.25 9.25 1.5 1.5\" stroke-linecap=\"butt\" />",
  "nest-clip": "<rect x=\"4\" y=\"4.5\" width=\"16\" height=\"15\" /><g data-part=\"clips\"><path d=\"M7.5 10h9\" /><path d=\"M7.5 14.5h6\" /></g>",
  "nle-slip": "<path d=\"M4 5.5v13\" /><path d=\"M20 5.5v13\" /><g data-part=\"media\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" /><path d=\"M9.5 12h5\" stroke-linecap=\"butt\" /></g>",
  "nle-slide": "<g data-part=\"clip\"><rect x=\"7\" y=\"6\" width=\"10\" height=\"12\" /></g><path d=\"M4.5 9.5 2.75 12l1.75 2.5\" stroke-linecap=\"butt\" /><path d=\"M19.5 9.5 21.25 12l-1.75 2.5\" stroke-linecap=\"butt\" />",
  "roll-edit": "<g data-part=\"cut\"><path d=\"M12 4v16\" stroke-linecap=\"butt\" /></g><path d=\"M8.5 9 5.5 12l3 3\" stroke-linecap=\"butt\" /><path d=\"m15.5 9 3 3-3 3\" stroke-linecap=\"butt\" /><path d=\"M3.5 12h5\" stroke-linecap=\"butt\" /><path d=\"M15.5 12h5\" stroke-linecap=\"butt\" />",
  "nle-lift": "<path d=\"M3.5 18.5h4.5\" /><path d=\"M16 18.5h4.5\" /><g data-part=\"clip\"><rect x=\"7.5\" y=\"4.5\" width=\"9\" height=\"6.25\" /></g><path d=\"M12 18.5v-5\" stroke-linecap=\"butt\" /><path d=\"m9.75 15.5 2.25-2.25 2.25 2.25\" stroke-linecap=\"butt\" />",
  "nle-extract": "<g data-part=\"l\"><path d=\"M3.5 15h4.5v4.5H3.5\" /></g><g data-part=\"r\"><path d=\"M20.5 15H16v4.5h4.5\" /></g><g data-part=\"up\"><path d=\"M12 12.5v-8\" stroke-linecap=\"butt\" /><path d=\"m9 7.5 3-3 3 3\" stroke-linecap=\"butt\" /></g>",
  "nle-overwrite": "<path d=\"M3.5 18.5h17\" /><rect x=\"7.5\" y=\"13.5\" width=\"9\" height=\"5\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"arrow\"><path d=\"M12 4.5v6.5\" stroke-linecap=\"butt\" /><path d=\"m9 8.5 3 3 3-3\" stroke-linecap=\"butt\" /></g>",
  "nle-insert": "<g data-part=\"l\"><path d=\"M3.5 16h4.5v4H3.5\" /></g><g data-part=\"r\"><path d=\"M20.5 16H16v4h4.5\" /></g><g data-part=\"down\"><path d=\"M12 4v8.5\" stroke-linecap=\"butt\" /><path d=\"m9 9.5 3 3 3-3\" stroke-linecap=\"butt\" /></g>",
  "multicam": "<rect x=\"3.5\" y=\"4.5\" width=\"7\" height=\"6\" /><rect x=\"13.5\" y=\"4.5\" width=\"7\" height=\"6\" /><rect x=\"3.5\" y=\"13.5\" width=\"7\" height=\"6\" /><g data-part=\"live\"><rect x=\"13.5\" y=\"13.5\" width=\"7\" height=\"6\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "video-scopes": "<path d=\"M8.5 4h7L20 8.5v7L15.5 20h-7L4 15.5v-7Z\" /><path d=\"M12 4v2.5M12 17.5V20M4 12h2.5M17.5 12H20\" stroke-linecap=\"butt\" /><rect x=\"11\" y=\"11\" width=\"2\" height=\"2\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"vec\"><path d=\"m12 12 3.25-3.25\" stroke-linecap=\"butt\" /><rect x=\"13.75\" y=\"7.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "media-proxy": "<rect x=\"3.5\" y=\"4.5\" width=\"10\" height=\"7.5\" /><g data-part=\"proxy\"><rect x=\"13\" y=\"13.5\" width=\"7.5\" height=\"6\" /></g><path d=\"M16.5 6h3v3\" /><path d=\"M7.5 18h-3v-3\" />",
  "conform": "<rect x=\"3.5\" y=\"5.5\" width=\"17\" height=\"13\" /><g data-part=\"tick\"><path d=\"m8.5 12 2.5 2.5 4.5-5\" stroke-linecap=\"butt\" /></g>",
  "play": "<g data-part=\"tri\"><path d=\"M6.75 5 18.75 12 6.75 19Z\" /></g>",
  "pause": "<g data-part=\"l\"><rect x=\"5.25\" y=\"4.5\" width=\"4.5\" height=\"15\" /></g><g data-part=\"r\"><rect x=\"14.25\" y=\"4.5\" width=\"4.5\" height=\"15\" /></g>",
  "loop-playback": "<g data-part=\"top\"><path d=\"M4.25 11V6H19\" /><path d=\"m16.5 3.5 2.5 2.5-2.5 2.5\" stroke-linecap=\"butt\" /></g><g data-part=\"bot\"><path d=\"M19.75 13v5H5\" /><path d=\"M7.5 15.5 5 18l2.5 2.5\" stroke-linecap=\"butt\" /></g>",
  "timeline-marker": "<path d=\"M4 6h16\" /><g data-part=\"pin\"><path d=\"M8.5 6h7v4.75L12 14.25 8.5 10.75Z\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M12 14v6\" stroke-linecap=\"butt\" /></g>",
  "pen-tool": "<g data-part=\"pen\"><path d=\"M11.5 7.5 7 9.75 4.5 19.5l9.75-2.5L16.5 12.5\" stroke-linejoin=\"bevel\" /><path d=\"m11.5 7.5 3-3 5 5-3 3Z\" /><path d=\"m5.5 18.5 5.25-5.25\" stroke-linecap=\"butt\" /><rect x=\"10.5\" y=\"11\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "boolean-union": "<g data-part=\"body\"><path d=\"M3.5 3.5h11v6h6v11h-11v-6h-6Z\" /></g><g data-part=\"weld\"><path d=\"M9.5 14.5 14.5 9.5\"  stroke-linecap=\"butt\" /></g>",
  "boolean-subtract": "<g data-part=\"cut\"><rect x=\"9.5\" y=\"3.5\" width=\"11\" height=\"11\"  /></g><path d=\"M9.5 9.5h-6v11h11v-6\" stroke-linecap=\"butt\" />",
  "frame-artboard": "<g data-part=\"tag\"><path d=\"M4 4h6.5\" /></g><rect x=\"4\" y=\"8\" width=\"16\" height=\"12\" /><g data-part=\"lines\"><path d=\"M8.5 12h3.5\" /><path d=\"M8.5 15.5h7\" /></g>",
  "auto-layout": "<g data-part=\"top\"><rect x=\"4\" y=\"4\" width=\"16\" height=\"4.5\" /></g><g data-part=\"gap\"><path d=\"M8 12h8\" /></g><g data-part=\"bot\"><rect x=\"4\" y=\"15.5\" width=\"16\" height=\"4.5\" /></g>",
  "component": "<path d=\"M4 4h7v9h9v7H4Z\" /><g data-part=\"slot\"><rect x=\"14.5\" y=\"4\" width=\"5.5\" height=\"5.5\" /></g><rect x=\"6.75\" y=\"14.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "mask-clip": "<rect x=\"3.5\" y=\"3.5\" width=\"11\" height=\"11\" /><path d=\"M14.5 9H10.5L9 10.5v4\" stroke-linecap=\"butt\" /><g data-part=\"clip\"><path d=\"M19.75 12.75v4.5l-2.5 2.5h-4.5\" /></g>",
  "snap-grid": "<g data-part=\"mag\"><path d=\"M4.5 9v8.5L7.5 20.5h9l3-3V9\" /><path d=\"M8 9v8h8V9\" /><rect x=\"4.5\" y=\"5\" width=\"3.5\" height=\"4\" /><rect x=\"16\" y=\"5\" width=\"3.5\" height=\"4\" /></g><g data-part=\"dot\"><rect x=\"10.85\" y=\"5.35\" width=\"2.3\" height=\"2.3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "histogram": "<path d=\"M3.5 19.5h17\" /><g data-part=\"b1\"><path d=\"M5.5 19.5V13\" stroke-linecap=\"butt\" /></g><g data-part=\"b2\"><path d=\"M9.75 19.5V8.5\" stroke-linecap=\"butt\" /></g><g data-part=\"b3\"><path d=\"M14.25 19.5V4.5\"  stroke-linecap=\"butt\" /></g><g data-part=\"b4\"><path d=\"M18.5 19.5V11\" stroke-linecap=\"butt\" /></g>",
  "eyedropper": "<g data-part=\"all\"><path d=\"m14.5 4.5 5 5-2 2-5-5Z\" /><path d=\"m12.5 6.5 5 5-7.5 7.5H5v-5Z\"  /><path d=\"m11 5 8 8\" /></g>",
  "lasso-select": "<g data-part=\"loop\"><path d=\"M5.5 14.5 4 9.5 8.5 4.75H16L20 9v6l-4.5 4H14\" stroke-linecap=\"butt\" /></g><g data-part=\"knot\"><rect x=\"4\" y=\"14.25\" width=\"3.5\" height=\"3.5\" /><rect x=\"10.75\" y=\"17\" width=\"3.5\" height=\"3.5\" /></g>",
  "magic-wand": "<path d=\"M9.5 5H4v15h15v-5.5\" /><g data-part=\"star\"><path d=\"M16.5 4v7\" stroke-linecap=\"butt\" /><path d=\"M13 7.5h7\" stroke-linecap=\"butt\" /></g><g data-part=\"pt\"><rect x=\"8.35\" y=\"13.35\" width=\"2.3\" height=\"2.3\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "clone-stamp": "<rect x=\"4\" y=\"4\" width=\"7\" height=\"7\" /><g data-part=\"dst\"><rect x=\"13\" y=\"13\" width=\"7\" height=\"7\" /><rect x=\"15.5\" y=\"15.5\" width=\"2\" height=\"2\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"arc\"><path d=\"M14 5.5h4.5V10\" /></g>",
  "healing-patch": "<g data-part=\"patch\"><path d=\"M5.5 14 14 5.5h2.5l2 2V10L10 18.5H7.5l-2-2Z\" /><path d=\"m7.75 11.75 4.5 4.5\" stroke-linecap=\"butt\" /><path d=\"m11.75 7.75 4.5 4.5\" stroke-linecap=\"butt\" /><rect x=\"10.75\" y=\"10.75\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "pathfinder": "<rect x=\"4\" y=\"4\" width=\"10.5\" height=\"10.5\" /><rect x=\"9.5\" y=\"9.5\" width=\"10.5\" height=\"10.5\" /><g data-part=\"core\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "offset-path": "<g data-part=\"outer\"><path d=\"M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4\" /></g><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\" />",
  "simplify-path": "<g data-part=\"curve\"><path d=\"M4.5 18 8.5 8.5h7L19.5 18\" /></g><rect x=\"3\" y=\"16.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"18\" y=\"16.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /><path d=\"M8.5 5.25h7\" />",
  "join-paths": "<g data-part=\"l\"><path d=\"M4.5 18.5V12L7.5 8h2\" stroke-linecap=\"butt\" /></g><g data-part=\"r\"><path d=\"M19.5 18.5V12L16.5 8h-2\" stroke-linecap=\"butt\" /></g><rect x=\"9.5\" y=\"5.5\" width=\"5\" height=\"5\" />",
  "text-type": "<g data-part=\"stem\"><path d=\"M5 7V5h14v2\" /><path d=\"M12 5v14.5\" stroke-linecap=\"butt\" /></g><path d=\"M9 19.5h6\" />",
  "layout-constraints": "<g data-part=\"box\"><rect x=\"8\" y=\"8\" width=\"8\" height=\"8\" /></g><path d=\"M12 3.5V8\" stroke-linecap=\"butt\" /><path d=\"M12 16v4.5\" stroke-linecap=\"butt\" /><path d=\"M3.5 12H8\" stroke-linecap=\"butt\" /><path d=\"M16 12h4.5\" stroke-linecap=\"butt\" />",
  "variants": "<path d=\"M4 8V4h4M16 4h4v4M20 16v4h-4M8 20H4v-4\" /><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"3.25\" /><g data-part=\"v2\"><rect x=\"7.5\" y=\"13.25\" width=\"9\" height=\"3.25\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "prototype": "<rect x=\"3.5\" y=\"5\" width=\"6.5\" height=\"6.5\" /><rect x=\"14\" y=\"12.5\" width=\"6.5\" height=\"6.5\" /><g data-part=\"flow\"><path d=\"M10 8.25h6v4.25\" stroke-linecap=\"butt\" /><path d=\"m14 10.75 2 2 2-2\" stroke-linecap=\"butt\" /></g>",
  "group": "<g data-part=\"bounds\"><path d=\"M4 7.5V4h3.5\" /><path d=\"M16.5 4H20v3.5\" /><path d=\"M20 16.5V20h-3.5\" /><path d=\"M7.5 20H4v-3.5\" /></g><rect x=\"7.5\" y=\"7.5\" width=\"4.5\" height=\"4.5\" /><rect x=\"12\" y=\"12\" width=\"4.5\" height=\"4.5\" />",
  "ungroup": "<g data-part=\"a\"><rect x=\"4\" y=\"4\" width=\"6.5\" height=\"6.5\" /></g><g data-part=\"b\"><rect x=\"13.5\" y=\"13.5\" width=\"6.5\" height=\"6.5\" /></g><path d=\"M15 4h5v5\" /><path d=\"M9 20H4v-5\" />",
  "undo": "<g data-part=\"arrow\"><path d=\"M8.5 6 4.5 10l4 4\" /><path d=\"M5 10h11l3.5 3.5v3L16 20h-6\" /></g>",
  "redo": "<g data-part=\"arrow\"><path d=\"m15.5 6 4 4-4 4\" /><path d=\"M19 10H8l-3.5 3.5v3L8 20h6\" /></g>",
  "save": "<g data-part=\"disk\"><path d=\"M4 4h12l4 4v12H4Z\" /><path d=\"M8 4v5h7V4\" stroke-linecap=\"butt\" /><rect x=\"8\" y=\"13.5\" width=\"8\" height=\"6.5\" /></g>",
  "export": "<path d=\"M4.5 14v6h15v-6\" /><g data-part=\"arrow\"><path d=\"M12 14V4\" stroke-linecap=\"butt\" /><path d=\"m8.5 7.5 3.5-3.5 3.5 3.5\" stroke-linecap=\"butt\" /></g>",
  "import": "<path d=\"M4.5 14v6h15v-6\" /><g data-part=\"arrow\"><path d=\"M12 4v10\" stroke-linecap=\"butt\" /><path d=\"m8.5 10.5 3.5 3.5 3.5-3.5\" stroke-linecap=\"butt\" /></g>",
  "duplicate": "<g data-part=\"copy\"><rect x=\"8.5\" y=\"8.5\" width=\"11.5\" height=\"11.5\" /></g><path d=\"M15.5 8.5V4H4v11.5h4.5\" />",
  "delete": "<g data-part=\"lid\"><path d=\"M4.5 7h15\" /><path d=\"M9.5 4h5\" /></g><path d=\"M6.5 7v13h11V7\" /><path d=\"M10 11v5\" stroke-linecap=\"butt\" /><path d=\"M14 11v5\" stroke-linecap=\"butt\" />",
  "visibility": "<path d=\"M3 12 7.5 6h9L21 12l-4.5 6h-9Z\" /><g data-part=\"pupil\"><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" /></g>",
  "lock": "<rect x=\"5\" y=\"10.5\" width=\"14\" height=\"9.5\" /><g data-part=\"shackle\"><path d=\"M8.5 10.5V6l2-2h3l2 2v4.5\" /></g><rect x=\"10.75\" y=\"14\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" />",
  "search": "<g data-part=\"loupe\"><path d=\"M7.5 4.25h6l3.25 3.25v6l-3.25 3.25h-6L4.25 13.5v-6Z\" /><path d=\"m15.5 15.5 4.5 4.5\" stroke-linecap=\"butt\" /></g>",
  "filter": "<g data-part=\"funnel\"><path d=\"M4 5h16l-6 7.25v5.25l-4 2v-7.25Z\" /></g>",
  "sort": "<g data-part=\"up\"><path d=\"M7.5 5v14\" stroke-linecap=\"butt\" /><path d=\"m4.5 8 3-3 3 3\" stroke-linecap=\"butt\" /></g><g data-part=\"dn\"><path d=\"M16.5 19V5\" stroke-linecap=\"butt\" /><path d=\"m13.5 16 3 3 3-3\" stroke-linecap=\"butt\" /></g>",
  "preferences": "<g data-part=\"hex\"><path d=\"M12 4.25 18.75 8v8L12 19.75 5.25 16V8Z\" /><rect x=\"9.5\" y=\"9.5\" width=\"5\" height=\"5\" /></g>",
  "hotkeys": "<rect x=\"3.5\" y=\"6\" width=\"17\" height=\"12\" /><g data-part=\"keys\"><path d=\"M7.5 10h2\" stroke-linecap=\"butt\" /><path d=\"M11 10h2\" stroke-linecap=\"butt\" /><path d=\"M14.5 10h2\" stroke-linecap=\"butt\" /><path d=\"M8 14h8\" stroke-linecap=\"butt\" /></g>",
  "measure": "<path d=\"M4.5 19.5 19.5 4.5\" stroke-linecap=\"butt\" /><path d=\"m7.5 13 2 2\" stroke-linecap=\"butt\" /><path d=\"m10.5 10 2 2\" stroke-linecap=\"butt\" /><path d=\"m13.5 7 2 2\" stroke-linecap=\"butt\" /><g data-part=\"a\"><path d=\"M4 15.5V20h4.5\" /></g><g data-part=\"b\"><path d=\"M15.5 4H20v4.5\" /></g>",
  "annotate": "<path d=\"M4.5 18.5 8 13h3.5L16 7l3.5-1\" /><g data-part=\"tip\"><rect x=\"18\" y=\"4.5\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M4.5 18.5h15\" />",
  "bookmark": "<g data-part=\"ribbon\"><path d=\"M6.5 4.5H19V20l-7-4-7 4V4.5Z\" /></g>",
  "collection": "<path d=\"M4 5h6l2 2.5h8V19H4Z\" /><g data-part=\"items\"><path d=\"M8 12.5h8\" /><path d=\"M8 15.75h5\" /></g>",
  "outliner": "<rect x=\"4\" y=\"4\" width=\"5\" height=\"5\" /><path d=\"M6.5 9v9.5h4\" stroke-linecap=\"butt\" /><path d=\"M6.5 13.5h4\" stroke-linecap=\"butt\" /><g data-part=\"c1\"><path d=\"M13.5 13.5h6.5\" /></g><g data-part=\"c2\"><path d=\"M13.5 18.5h6.5\" /></g>",
  "properties": "<path d=\"M4 6.5h16\" /><path d=\"M4 12h16\" /><path d=\"M4 17.5h16\" /><g data-part=\"k1\"><rect x=\"6.75\" y=\"4.75\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k2\"><rect x=\"13.75\" y=\"10.25\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"k3\"><rect x=\"8.75\" y=\"15.75\" width=\"3.5\" height=\"3.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "modifier-stack": "<g data-part=\"flow\"><path d=\"M5.5 4.5V19\" stroke-linecap=\"butt\" /><path d=\"m3.5 17 2 2 2-2\" stroke-linecap=\"butt\" /></g><rect x=\"10\" y=\"4.5\" width=\"10\" height=\"5.5\" /><g data-part=\"out\"><rect x=\"10\" y=\"13\" width=\"10\" height=\"5.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "multires": "<path d=\"M4 7.5V4h3.5\" /><path d=\"M16.5 4H20v3.5\" /><path d=\"M20 16.5V20h-3.5\" /><path d=\"M7.5 20H4v-3.5\" /><g data-part=\"lvl\"><rect x=\"7.5\" y=\"7.5\" width=\"9\" height=\"9\" /><path d=\"M12 7.5v9\" stroke-linecap=\"butt\" /><path d=\"M7.5 12h9\" stroke-linecap=\"butt\" /></g>",
  "apply": "<path d=\"M20 11.5V20H4V4h11.5\" /><g data-part=\"check\"><path d=\"m8.5 11.5 3 3 8.5-8.5\" stroke-linejoin=\"bevel\" /></g>",
  "clear": "<g data-part=\"x\"><path d=\"M6 6l12 12\" /><path d=\"M18 6 6 18\" /></g>",
  "sculta": "<g data-part=\"sphere\"><path d=\"M12.5 3h5L21 6.5v5L17.5 15h-5L9 11.5v-5Z\" /></g><path d=\"M9 9H3v12h12v-6\" stroke-linecap=\"butt\" />",
  "hullyeah": "<g data-part=\"hull\"><path d=\"M3.75 3.75h9.75l6.75 6.75v9.75H8.25L3.75 15.75Z\" /></g><g data-part=\"pts\"><rect x=\"7.35\" y=\"7\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"14.5\" y=\"13.35\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /><rect x=\"8.85\" y=\"14.15\" width=\"2.5\" height=\"2.5\" fill=\"currentColor\" stroke=\"none\" /></g>",
  "bonedry": "<path d=\"M3.75 20.5h9\" /><path d=\"M8.25 16.5v4\" stroke-linecap=\"butt\" /><rect x=\"6\" y=\"12\" width=\"4.5\" height=\"4.5\" /><g data-part=\"arm\"><rect x=\"13\" y=\"4\" width=\"4.5\" height=\"4.5\" /><path d=\"m10.5 12 2.5-3.5\" stroke-linecap=\"butt\" /><path d=\"m17.5 8.5 2.75 2.75\" stroke-linecap=\"butt\" /></g>",
  "jolteon": "<path d=\"M3 19.5h18\" /><g data-part=\"ray\"><path d=\"m4 5 8 8 8-8\" stroke-linecap=\"butt\" /><path d=\"M15.5 5H20v4.5\" /></g>",
  "rootcause": "<path d=\"M4.5 20.25h15\" /><g data-part=\"plant\"><path d=\"M12 20.25v-12\" stroke-linecap=\"butt\" /><path d=\"m12 15.25-6-6\" stroke-linecap=\"butt\" /><path d=\"m12 15.25 6-6\" stroke-linecap=\"butt\" /><path d=\"M8.25 4.5 12 8.25l3.75-3.75\" stroke-linecap=\"butt\" /></g>",
  "clipen": "<rect x=\"9.75\" y=\"5.5\" width=\"4.5\" height=\"4.5\" /><g data-part=\"lbar\"><path d=\"M5.25 7.75h4.5\" stroke-linecap=\"butt\" /></g><g data-part=\"rbar\"><path d=\"M14.25 7.75h4.5\" stroke-linecap=\"butt\" /></g><g data-part=\"ldot\"><rect x=\"2\" y=\"6.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><g data-part=\"rdot\"><rect x=\"19\" y=\"6.25\" width=\"3\" height=\"3\" fill=\"currentColor\" stroke=\"none\" /></g><path d=\"M9.75 9.25 6.5 11.5 5 20.5\" stroke-linecap=\"butt\" /><path d=\"M14.25 9.25 17.5 11.5 19 20.5\" stroke-linecap=\"butt\" />",
  "planner": "<g data-part=\"in\"><rect x=\"3\" y=\"4\" width=\"5\" height=\"5\" /><rect x=\"3\" y=\"15\" width=\"5\" height=\"5\" /></g><g data-part=\"out\"><rect x=\"15.5\" y=\"9.5\" width=\"5.5\" height=\"5\" /></g><path d=\"M8 6.5h3.5v11H8\" stroke-linecap=\"butt\" /><g data-part=\"wire\"><path d=\"M11.5 12h4\" stroke-linecap=\"butt\" /></g>",
  "solid": "<g data-part=\"cube\"><path d=\"M12 3 20.25 7.75v8.5L12 21 3.75 16.25v-8.5Z\" /><path d=\"M3.75 7.75 12 12.5l8.25-4.75\" stroke-linecap=\"butt\" /><path d=\"M12 12.5V21\" stroke-linecap=\"butt\" /></g>",
  "wireframe": "<g data-part=\"cube\"><path d=\"M9.5 4H20v10.5L14.5 20H4V9.5Z\" /><path d=\"M4 9.5h10.5V20\" stroke-linecap=\"butt\" /><path d=\"M9.5 6.5v8h8\" stroke-linecap=\"butt\" /><path d=\"m14.5 9.5 5.5-5.5\" stroke-linecap=\"butt\" /><path d=\"m6 18 3.5-3.5\" stroke-linecap=\"butt\" /></g>",
  "splat": "<g data-part=\"s1\"><path d=\"M4.2 10.25 5.65 5.4 10.5 3.95 9.05 8.8Z\" /></g><g data-part=\"s2\"><path d=\"M15.5 7.6 19.6 8.7 20.8 12.9 16.7 11.8Z\" /></g><g data-part=\"s3\"><path d=\"M5.75 18.2 11.1 15.75 16.45 18.2 11.1 20.65Z\" /></g>",
  "sdf": "<rect x=\"10.6\" y=\"10.6\" width=\"2.8\" height=\"2.8\" fill=\"currentColor\" stroke=\"none\" /><g data-part=\"mid\"><path d=\"M9.75 7h4.5l2.75 2.75v4.5L14.25 17h-4.5L7 14.25v-4.5Z\" /></g><g data-part=\"outer\"><path d=\"M4.5 7.5 8 4h8l3.5 3.5\" /><path d=\"M19.5 16.5 16 20H8l-3.5-3.5\" /></g>",
  "soft-body": "<g data-part=\"mesh\"><path d=\"m4 5.5 5-2 6 3 5-1.5-1.5 6.5L20 18.5l-5 2-6-3-5 1.5 1.5-6.5Z\" /><path d=\"m5.5 12 4.5-1.5 5 2 3.5-1\" stroke-linecap=\"butt\" /></g>"
};

export const StudioIcon = React.forwardRef<SVGSVGElement, StudioIconProps>(
  function StudioIcon(
    {
      name,
      variant = "rounded",
      size = 24,
      color = "currentColor",
      animate = "none",
      className,
      style,
      ...rest
    },
    ref
  ) {
    const isSharp = variant === "sharp";
    const markup = isSharp ? SHARP_PATHS[name] : ROUNDED_PATHS[name];
    return (
      <svg
        ref={ref}
        xmlns="http://www.w3.org/2000/svg"
        width={size}
        height={size}
        viewBox="0 0 24 24"
        fill="none"
        stroke="currentColor"
        strokeWidth={2}
        strokeLinecap={isSharp ? "square" : "round"}
        strokeLinejoin={isSharp ? "miter" : "round"}
        data-icon={name}
        data-variant={variant}
        data-animate={animate}
        className={className ? `si-icon ${className}` : "si-icon"}
        style={{ color, ...style }}
        aria-hidden={rest["aria-label"] ? undefined : true}
        dangerouslySetInnerHTML={{ __html: markup }}
        {...rest}
      />
    );
  }
);
