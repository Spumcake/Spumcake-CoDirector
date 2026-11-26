# Spumcake for Desktop — overview

Spumcake for Desktop is the open-source desktop app of Spumcake, an AI-native entertainment and technology company: a Codex for creatives. It is an AI-native video authoring tool that realizes a creative vision one scene at a time. The user opens the folders that hold a film's material, builds a scene on its master timeline, and directs an assistant that generates, compares and revises the shots and clips in it, until the master timeline is exported as video. It is for creative professionals and enthusiasts, from indie artists up, who direct the work rather than hand-make every frame, and it is how they make an animated pilot in months instead of years. It works with the user's own generation endpoints and keys, and shows every price before anything is spent.

A film is conceived in an agent app, such as Claude Code or the Claude desktop app, with Spumcake-Skills: research, premise design, concept artwork, writing, and staging challenges. That work lands in a library, a folder of media, data and prompts that says what each thing is and whether it is canonical. Spumcake for Desktop realizes the film from that library. Both read and write the same folders, so either picks up where the other left off.

## What 1.0 is

Version 1.0 is finished when the user can do all of this in it, on real models, with no scripts or tools outside it and the agent app it works beside:

1. **Set up.** Install it on Linux with Spumcake-Skills, add their own keys for endpoints such as OpenRouter and fal, and see each model's price. When Skills cannot be found, it says so and how to fix it.
2. **Open a scene.** From the start screen, open a folder: an untitled scene opens with an empty master timeline, the way a new document opens in Photoshop. Add more folders, set the scene's library folder, and save the scene as a file. Reopening it brings back its folders, sessions, open documents and layout. Several scenes can share one library.
3. **Read the scene's canon.** Browse the library: every character, place, prop and reference, and which are canonical. Open the scene recipe, which the assistant keeps: a copy of the scene's canonical cells and what each clip is for. Edit anything in it, re-render its media, and go straight to where each piece is used.
4. **Direct the assistant.** Talk to it in sessions kept with the scene; mention a shot, clip or library item with @, attach files, and call skills with /. Choose the model, the effort and the permission mode. See a plan and its price before anything is spent, within a budget. Jobs run in the background with progress and a notification while the user keeps working. Spend is always visible, any turn can be rewound, and replies can be rated.
5. **Build the set.** The assistant assembles a place from simple geometry and generated 3D models, gives each shot a named camera with its lens and move, and shows it in a physically based viewport. The path tracer renders each camera's canonical reference shots, with depth, edge, normal and object passes, into the library.
6. **Lay out the scene.** Place shots and clips on the master timeline, open a shot in place, and time the scene to an animatic with scratch sound.
7. **Make each clip.** Open a clip in its own tab with its own timeline. Generate images and video takes in rounds, conditioned on the set's renders, keyframes and sound. Compare takes side by side, over the animatic, and before and after a change; edit by instruction or by sketching over a frame with a pen; approve one, and it takes its place on the master timeline.
8. **Make the sound.** Generate a voice for each line, and effects and music, on separate tracks, with levels, fades and a mix.
9. **Review the scene.** Play the master timeline; see each shot's status, approved take and cost; leave notes on a frame; see which shots a library change has made out of date, and have the assistant redo only those.
10. **Export.** Export the master timeline as video at a chosen size and frame rate, with normalised loudness.
11. **Work from an agent app.** An agent app connected to the open window sends the assistant messages, reads its sessions, and looks up scenes, shots and files, while the user watches the work happen in the window.

1.0 is accepted when the owner makes two scenes in it: Last order, Spumcake's one-shot benchmark, remade from its library; and a scene of several shots with two characters in conversation, made first in an agent app as the next benchmark.

## Where it is going

After 1.0 it grows from a scene to a pilot: many scenes sharing one library, delivery to broadcast standards, interchange with other editors, macOS and Windows, and the tools a small studio expects. Generation can also be paid for with Spumcake platform credits, and Spumcake's original media is fully open for remixing and editing in it.

## What is always true

- **One program, one frame.** A window shows one scene in a desktop frame: a menubar with every command and its shortcut, an options bar, a rail, a side panel, docked tabbed panels on the left, right and bottom, document tabs, a tool column, and a status bar. It is built at desktop density, dark by default with a light theme, and scales with one UI-scale setting.
- **The rail.** Its top items switch the side panel between the Explorer, the Library, the Scene recipe, Sessions and Jobs. Its bottom items open popup menus.
- **Documents.** Tabs hold documents: the master timeline and clips. The active document fills the options bar, the tool column and the timeline panel. A shot opens in place on the master timeline.
- **The assistant is a panel.** The conversation docks like any other panel and never takes over the frame.
- **Folders are the truth.** A scene is a file beside the user's folders, like a VS Code workspace, and everything it makes is a plain file in those folders that an agent app can read. Only settings and keys live outside them.
- **Rendering.** A physically based viewport on Bevy's renderer, and Cycles, embedded as a library, as the path tracer. They share glTF scenes and metallic-roughness materials, so the viewport and the final render show the same set from the same camera.
- **Spending.** Every request goes to the user's own endpoint, is priced before it runs, and is recorded with its prompt, references, model and cost.
- **The stack.** Rust, egui, Bevy, and Cycles through a small C++ shim; Iconoir icons. No Electron, Tauri, web target, or Blender.

## References

The frame follows Photoshop for density and docked panels, and VS Code for folders, workspaces and the rail. Rendering follows Blender's split between Material Preview and Cycles. Last order, Spumcake's finished benchmark scene, is the closest analogue to a library: what it holds, and how it marks what is canonical. Its folder layout is not the model; the library's is designed to separate media, data and prompts. Spumcake for Desktop 0.1, the prototype in this repository's history, is a reference codebase: its drawing engine, media playback, model connections, endpoints, request runner and Markdown display are carried over when a version needs them.

## What it will never be

- The whole pipeline: conceiving a film stays in the agent app.
- A chat app with a canvas, or a web app in a window.
- Separate programs held together by a protocol.
- Blender in a box: it never embeds or runs Blender.
- Locked to one company's models.
- A product with accounts, sync or collaboration, until the platform's credits need them.

## Words we use

- **Scene:** a saved file holding its folders, library location, sessions, layout and master timeline; the unit of work.
- **Master timeline:** the scene's document of shots and clips, and what is exported.
- **Shot:** a span of the master timeline that holds clips; it opens in place.
- **Clip:** a piece of media with its context from the library; it opens in its own tab with its own timeline, and holds only clips of the categories it allows.
- **Library:** the folder a scene draws its media, data and prompts from.
- **Scene recipe:** the assistant's frame of reference for a scene: its canonical cells and what each clip is for.
- **Assistant:** the AI agent inside Spumcake for Desktop.
- **Agent app:** an outside agent harness, such as Claude Code, working on the same folders.
- **Session:** a conversation with the assistant, kept with its scene.
