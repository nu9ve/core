#if os(macOS)
import SwiftUI

struct StageView: View {
    @ObservedObject var model: StageModel
    let scale: Double
    /// A still for `StageInstaller.picture`: a renderer draws no timeline.
    var still = false

    var body: some View {
        let size = model.spec.size, page = model.spec.page
        ZStack(alignment: .topLeading) {
            if let painter = model.painter {
                if still { painter(model.frame) } else { StageScene(model: model, style: model.style, painter: painter, scale: scale).id(model.style.id).transition(.opacity) }
            }
            StagePage(model: model, still: still)
                .frame(width: page.width, height: page.height, alignment: .topLeading)
                // With Aumentar contraste the page is a sheet over the drawing.
                .background { if model.contrast.on { RoundedRectangle(cornerRadius: 8).fill(Color(stage: model.colors.paper)).overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(Color(stage: model.colors.line))).padding(-10) } }
                .offset(x: page.minX, y: page.minY)
            if let at = model.spec.buttons {
                StageButtons(model: model).foregroundStyle(Color(stage: model.colors.ink)).position(at)
            }
        }
        .frame(width: size.width, height: size.height)
        .animation(model.moves ? .easeInOut(duration: 0.35) : nil, value: model.style.id)
        .scaleEffect(scale)
        .frame(width: size.width * scale, height: size.height * scale)
        .environment(\.colorScheme, model.colors.dark ? .dark : .light)
    }
}

private struct StageScene: View {
    @ObservedObject var model: StageModel
    let style: StageStyle, painter: StagePainter, scale: Double
    var body: some View {
        TimelineView(.animation(minimumInterval: model.moves ? nil : 0.25, paused: model.unseenDrawing)) { time in
            let _ = model.advance(to: time.date.timeIntervalSinceReferenceDate)
            painter(model.frame)
        }
        .overlay {
            if model.moves, !style.pads.isEmpty || style.record != nil { StageHand(model: model, style: style, scale: scale) }
        }
        .accessibilityHidden(true)
    }
}

/// The sound, the Dock and the way out: in the page's corner, or where the drawing has a place for them.
private struct StageButtons: View {
    @ObservedObject var model: StageModel
    var body: some View {
        HStack(spacing: 4) {
            small(model.muted ? "speaker.slash.fill" : "speaker.wave.2.fill", model.muted ? model.say("Activar el sonido", "Turn the sound on") : model.say("Silenciar", "Mute")) { model.mute() }
                .keyboardShortcut("m", modifiers: [])
            small("minus", model.say("Minimizar", "Minimize")) { model.window?.miniaturize(nil) }
                .keyboardShortcut("m", modifiers: .command)
            small("xmark", model.page == .installing ? model.say("Cancelar", "Cancel") : model.say("Cerrar", "Close")) { model.quit() }
                .keyboardShortcut(.cancelAction)
                .disabled(model.page == .installing && !model.canCancel)
        }
    }
    private func small(_ symbol: String, _ name: String, act: @escaping () -> Void) -> some View {
        Button(action: act) { Image(systemName: symbol).font(.system(size: 14, weight: .semibold)).frame(width: 30, height: 30).contentShape(Rectangle()) }
            .buttonStyle(QuietAct(look: model.colors, square: true)).accessibilityLabel(name).help(name)
    }
}

private struct StagePage: View {
    @ObservedObject var model: StageModel
    let still: Bool
    @State private var details = false
    private var look: StageLook { model.colors }
    private var ink: Color { Color(stage: look.ink) }
    private var accent: Color { Color(stage: look.accent) }
    private var name: String { model.install.app }
    private var back: String { say("Volver", "Back") }
    private var question: String { model.spec.question ?? say("¿Cómo quieres que arranque?", "How should it start?") }
    private func say(_ es: String, _ en: String) -> String { model.say(es, en) }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 4) {
                Text(title).font(look.titleFont.map { .custom($0, fixedSize: look.titleSize) } ?? .system(size: look.titleSize, weight: .bold))
                    .minimumScaleFactor(0.7).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer()
                if model.spec.buttons == nil { StageButtons(model: model) }
            }
            content.padding(.top, 8)
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                if model.page == .welcome {
                    if model.arranging { quiet(back) { model.arrange(false) } } else {
                        quiet(details ? back : say("Detalles", "Details")) { model.effect("select"); details.toggle() }
                        if !details, canDrag { quiet(say("Prefiero arrastrar", "I’d rather drag it")) { model.arrange(true) } }
                    }
                }
                Spacer()
                actions
            }
        }
        .foregroundStyle(ink)
        .animation(model.moves ? .easeOut(duration: 0.22) : nil, value: model.page)
    }

    private var title: String {
        switch model.page {
        case .welcome: details ? say("Qué hace", "What it does") : model.solving?.title ?? model.wait?.title
            ?? (model.arranging ? say("Arrastra \(name)", "Drag \(name)") : say("Instalar \(name)", "Install \(name)"))
        case .installing: say("Instalando \(name)", "Installing \(name)")
        case .done: model.readyTitle
        case .cancelled: say("Cancelado", "Cancelled")
        case .failed: say("No se instaló", "It was not installed")
        }
    }

    @ViewBuilder private var content: some View {
        switch model.page {
        case .welcome where details:
            VStack(alignment: .leading, spacing: 9) {
                fact(say("Copia", "Copies"), say("\(name).app en \(folder). No pide tu contraseña ni instala nada más.",
                                              "\(name).app to \(folder). It asks for no password and installs nothing else."))
                ForEach(model.spec.details.indices, id: \.self) { fact(model.spec.details[$0].label, model.spec.details[$0].text) }
            }
        case .welcome where model.arranging:
            VStack(alignment: .leading, spacing: 18) {
                Text(model.wait?.text ?? say("Suelta \(name) sobre la carpeta y se instala igual.", "Drop \(name) on the folder and it installs just the same.")).font(look.body(15)).fixedSize(horizontal: false, vertical: true)
                StageDrag(model: model, folder: folder, still: still)
            }
        case .welcome:
            VStack(alignment: .leading, spacing: 14) {
                Text(model.solving?.text ?? model.wait?.text ?? model.spec.what).font(look.body(15)).fixedSize(horizontal: false, vertical: true)
                if let problem = model.problem { Text(problem).font(look.body(14, .semibold)).fixedSize(horizontal: false, vertical: true) }
                VStack(alignment: .leading, spacing: 7) {
                    fact(say("Versión", "Version"), versionLine)
                    fact(say("Dónde", "Where"), folder)
                    if model.install.demo { fact(say("Demostración", "Demo"), say("Esta vez no cambia nada en tu Mac.", "This time nothing changes on your Mac.")) } else {
                        ForEach(model.spec.facts.indices, id: \.self) { fact(model.spec.facts[$0].label, model.spec.facts[$0].text) }
                    }
                }
                if model.spec.styles.count > 1 { choice }
            }
        case .installing:
            VStack(alignment: .leading, spacing: 12) {
                Text("\(model.percent) %").font(look.body(46, .bold).monospacedDigit()).foregroundStyle(accent)
                Capsule().fill(Color(stage: look.line).opacity(0.45)).frame(height: 6)
                    .overlay(alignment: .leading) {
                        GeometryReader { room in Capsule().fill(accent).frame(width: max(6, room.size.width * Double(model.percent) / 100)) }
                    }
                    .animation(.linear(duration: 0.08), value: model.percent)
                    .accessibilityElement().accessibilityLabel(say("Instalación", "Installation")).accessibilityValue("\(model.percent) %")
                Text(model.canCancel || still ? model.spec.doing : say("Termino.", "Finishing.")).font(look.body(14))
            }
        case .done:
            VStack(alignment: .leading, spacing: 8) {
                Text(model.readyText).font(look.body(15))
                if let opens = model.opensWith { Text(opens).font(look.body(14)).fixedSize(horizontal: false, vertical: true) }
                Text((model.disk == nil ? "" : say("El disco se expulsa solo al salir. ", "The disk ejects itself when you leave. ")) + say("Puedes borrar la descarga.", "You can delete the download."))
                    .font(look.body(14)).opacity(look.contrast ? 1 : 0.85)
            }
        case .cancelled:
            Text(say("No se instaló nada. Lo que tenías sigue igual.", "Nothing was installed. What you had is as it was.")).font(look.body(15)).fixedSize(horizontal: false, vertical: true)
        case .failed(let why):
            Text(why).font(look.body(15)).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var choice: some View {
        // With pictures the choice takes its own line.
        let pictured = model.spec.styles.contains { model.picture(of: $0) != nil }
        let asked = Text(question).font(look.body(13, .semibold)).foregroundStyle(accent)
        let row = HStack(spacing: 8) {
            ForEach(model.spec.styles) { style in
                let on = style.id == model.style.id
                Button { model.choose(style) } label: { Text(style.label) }
                    .buttonStyle(ChoiceAct(look: look, on: on, picture: model.picture(of: style), moves: model.moves) { model.effect("hover") })
                    .accessibilityLabel(style.label)
                    .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        return Group {
            if pictured { VStack(alignment: .leading, spacing: 7) { asked; row } } else { HStack(spacing: 12) { asked; row } }
        }
        .accessibilityElement(children: .contain).accessibilityLabel(question)
    }

    @ViewBuilder private var actions: some View {
        switch model.page {
        case .welcome where model.arranging: EmptyView()
        case .welcome where model.solving != nil: EmptyView()
        case .welcome where model.wait?.act != nil: main(model.wait?.act?.label ?? "") { model.solve() }
        case .welcome:
            if case .newer = model.found {
                quiet(say("Reemplazar", "Replace")) { model.begin() }.disabled(!model.canInstall)
                main(say("Abrir la que tengo", "Open the one I have")) { model.open() }
            } else { main(label) { model.begin() }.disabled(!model.canInstall).opacity(model.canInstall ? 1 : 0.45) }
        case .installing: quiet(say("Cancelar", "Cancel")) { model.cancel() }.disabled(!model.canCancel).opacity(model.canCancel ? 1 : 0.45)
        case .done: main(model.style.open ?? say("Abrir", "Open")) { model.open() }
        case .failed, .cancelled: main(back) { model.back() }
        }
    }
    private var label: String {
        switch model.found {
        case .nothing, .newer: model.style.install ?? say("Instalar", "Install")
        case .older: say("Actualizar", "Update")
        case .same: say("Instalar de nuevo", "Install again")
        }
    }
    /// Going back to an older version is asked for by its own button.
    private var canDrag: Bool { if case .newer = model.found { false } else { model.wait?.act == nil } }
    private var versionLine: String {
        switch model.found {
        case .nothing: model.version
        case .older(let there): say("\(model.version), en lugar de la \(there)", "\(model.version), in place of \(there)")
        case .same: say("\(model.version), la misma que ya tienes", "\(model.version), the one you already have")
        case .newer(let there): say("\(model.version). Ya tienes una más nueva, la \(there)", "\(model.version). You already have a newer one, \(there)")
        }
    }
    private var folder: String { model.folder }

    private func fact(_ name: String, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(name).font(look.body(13, .semibold)).foregroundStyle(accent).frame(width: 96, alignment: .leading)
            Text(text).font(look.body(13)).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
    private func main(_ title: String, act: @escaping () -> Void) -> some View {
        Button(title, action: act).buttonStyle(MainAct(look: look) { model.effect("hover\(Int.random(in: 0...2))") }).keyboardShortcut(.defaultAction)
    }
    private func quiet(_ title: String, act: @escaping () -> Void) -> some View {
        Button(title, action: act).buttonStyle(QuietAct(look: look))
    }
}

private struct MainAct: ButtonStyle {
    let look: StageLook, hover: () -> Void
    @State private var over = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(look.body(15, .bold)).lineLimit(1).fixedSize().foregroundStyle(Color(stage: look.go.text))
            .padding(.horizontal, 22).frame(height: 40)
            .background(LinearGradient(colors: [Color(stage: look.go.top), Color(stage: look.go.bottom)], startPoint: .top, endPoint: .bottom),
                        in: .rect(cornerRadius: look.radius))
            .shadow(color: Color(stage: look.accent).opacity(look.dark ? (over ? 0.55 : 0.22) : over ? 0.35 : 0), radius: over ? 14 : 7)
            .scaleEffect(configuration.isPressed ? 0.97 : 1)
            .animation(.easeOut(duration: 0.14), value: over)
            .onHover { inside in over = inside; if inside { hover() } }
    }
}

private struct QuietAct: ButtonStyle {
    let look: StageLook
    var square = false
    @State private var over = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(look.body(14, .medium)).lineLimit(1).fixedSize().foregroundStyle(Color(stage: look.ink))
            .padding(.horizontal, square ? 0 : 14).frame(height: square ? 30 : 40)
            .background(Color(stage: look.selected).opacity(configuration.isPressed ? 1 : over ? 0.85 : square ? 0 : look.contrast ? 0 : 0.5), in: .rect(cornerRadius: look.radius))
            .background { if look.contrast { RoundedRectangle(cornerRadius: look.radius).fill(Color(stage: look.paper)).overlay(RoundedRectangle(cornerRadius: look.radius).strokeBorder(Color(stage: look.line))) } }
            .onHover { over = $0 }
    }
}

private struct ChoiceAct: ButtonStyle {
    let look: StageLook, on: Bool, picture: NSImage?, moves: Bool, hover: () -> Void
    @State private var over = false
    func makeBody(configuration: Configuration) -> some View {
        HStack(spacing: 9) {
            if let picture {
                Image(nsImage: picture).resizable().interpolation(.high).frame(width: 36, height: 36)
                    .scaleEffect(over && moves ? 1.12 : 1).animation(.easeOut(duration: 0.16), value: over)
            }
            configuration.label.font(look.body(picture == nil ? 13 : 14, on ? .bold : .medium)).foregroundStyle(Color(stage: look.ink))
        }
            .padding(.leading, picture == nil ? 12 : 7).padding(.trailing, picture == nil ? 12 : 14).frame(height: picture == nil ? 28 : 46)
            .background(Color(stage: look.selected).opacity(on ? 1 : over ? 0.6 : 0), in: .rect(cornerRadius: look.radius))
            .overlay(RoundedRectangle(cornerRadius: look.radius).strokeBorder(Color(stage: on ? look.accent : look.line), lineWidth: on ? (look.contrast ? 3 : 1.5) : 1))
            .contentShape(Rectangle())
            .onHover { over = $0; if $0, picture != nil { hover() } }
    }
}
#endif
