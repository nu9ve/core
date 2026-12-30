#if os(macOS)
import SwiftUI

struct StageView: View {
    let model: StageModel
    let scale: Double
    /// A still for `StageInstaller.picture`: a renderer draws no timeline.
    var still = false

    var body: some View {
        let size = model.spec.size, page = model.spec.page
        ZStack(alignment: .topLeading) {
            if let painter = model.painter {
                if still { painter(model.frame) } else { StageScene(model: model, painter: painter).id(model.style.id).transition(.opacity) }
            }
            StagePage(model: model, still: still)
                .frame(width: page.width, height: page.height, alignment: .topLeading)
                .offset(x: page.minX, y: page.minY)
        }
        .frame(width: size.width, height: size.height)
        .animation(model.moves ? .easeInOut(duration: 0.35) : nil, value: model.style.id)
        .scaleEffect(scale)
        .frame(width: size.width * scale, height: size.height * scale)
        .environment(\.colorScheme, model.style.look.dark ? .dark : .light)
    }
}

private struct StageScene: View {
    let model: StageModel, painter: StagePainter
    var body: some View {
        TimelineView(.animation(minimumInterval: model.moves ? nil : 0.25)) { time in
            let _ = model.frame.advance(to: time.date.timeIntervalSinceReferenceDate, goal: model.progress, sound: model.sound, moves: model.moves)
            painter(model.frame)
        }
        .accessibilityHidden(true)
    }
}

private struct StagePage: View {
    let model: StageModel, still: Bool
    @State private var details = false
    private var look: StageLook { model.style.look }
    private var ink: Color { Color(stage: look.ink) }
    private var accent: Color { Color(stage: look.accent) }
    private var name: String { model.install.app }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            HStack(alignment: .top, spacing: 4) {
                Text(title).font(look.titleFont.map { .custom($0, fixedSize: look.titleSize) } ?? .system(size: look.titleSize, weight: .bold))
                    .minimumScaleFactor(0.7).lineLimit(1).accessibilityAddTraits(.isHeader)
                Spacer()
                small(model.muted ? "speaker.slash.fill" : "speaker.wave.2.fill", model.muted ? "Activar el sonido" : "Silenciar") { model.mute() }
                    .keyboardShortcut("m", modifiers: [])
                small("xmark", "Cerrar") { model.quit() }
                    .keyboardShortcut(.cancelAction)
                    .disabled(model.page == .installing)
            }
            content.padding(.top, 8)
            Spacer(minLength: 0)
            HStack(spacing: 10) {
                if model.page == .welcome {
                    if model.arranging { quiet("Volver") { model.arrange(false) } } else {
                        quiet(details ? "Volver" : "Detalles") { model.effect("select"); details.toggle() }
                        if !details, canDrag { quiet("Prefiero arrastrar") { model.arrange(true) } }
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
        case .welcome: details ? "Qué hace" : model.wait?.title ?? (model.arranging ? "Arrastra \(name)" : "Instalar \(name)")
        case .installing: "Instalando \(name)"
        case .done: "\(name) \(model.style.ready)"
        case .failed: "No se instaló"
        }
    }

    @ViewBuilder private var content: some View {
        switch model.page {
        case .welcome where details:
            VStack(alignment: .leading, spacing: 9) {
                fact("Copia", "\(name).app en \(folder). No pide tu contraseña ni instala nada más.")
                ForEach(model.spec.details.indices, id: \.self) { fact(model.spec.details[$0].label, model.spec.details[$0].text) }
            }
        case .welcome where model.arranging:
            VStack(alignment: .leading, spacing: 18) {
                Text(model.wait?.text ?? "Suelta \(name) sobre la carpeta y se instala igual.").font(.system(size: 15)).fixedSize(horizontal: false, vertical: true)
                StageDrag(model: model, folder: folder, still: still)
            }
        case .welcome:
            VStack(alignment: .leading, spacing: 14) {
                Text(model.wait?.text ?? model.spec.what).font(.system(size: 15)).fixedSize(horizontal: false, vertical: true)
                VStack(alignment: .leading, spacing: 7) {
                    fact("Versión", versionLine)
                    fact("Dónde", folder)
                    if model.install.demo { fact("Demostración", "Esta vez no cambia nada en tu Mac.") } else {
                        ForEach(model.spec.facts.indices, id: \.self) { fact(model.spec.facts[$0].label, model.spec.facts[$0].text) }
                    }
                }
                if model.spec.styles.count > 1 { choice }
            }
        case .installing:
            VStack(alignment: .leading, spacing: 12) {
                Text("\(model.percent) %").font(.system(size: 46, weight: .bold).monospacedDigit()).foregroundStyle(accent)
                Capsule().fill(Color(stage: look.line).opacity(0.45)).frame(height: 6)
                    .overlay(alignment: .leading) {
                        GeometryReader { room in Capsule().fill(accent).frame(width: max(6, room.size.width * Double(model.percent) / 100)) }
                    }
                    .animation(.linear(duration: 0.08), value: model.percent)
                    .accessibilityElement().accessibilityLabel("Instalación").accessibilityValue("\(model.percent) %")
                Text(model.spec.doing).font(.system(size: 14))
            }
        case .done:
            VStack(alignment: .leading, spacing: 8) {
                Text("Ya está en \(folder).").font(.system(size: 15))
                Text(model.disk == nil ? "Puedes borrar la descarga." : "El disco se expulsa solo al salir. Puedes borrar la descarga.").font(.system(size: 14)).opacity(0.85)
            }
        case .failed(let why):
            Text(why).font(.system(size: 15)).fixedSize(horizontal: false, vertical: true)
        }
    }

    private var choice: some View {
        HStack(spacing: 8) {
            Text(model.spec.question).font(.system(size: 13, weight: .semibold)).foregroundStyle(accent).padding(.trailing, 4)
            ForEach(model.spec.styles) { style in
                let on = style.id == model.style.id
                Button(style.label) { model.choose(style) }
                    .buttonStyle(ChoiceAct(look: look, on: on))
                    .accessibilityAddTraits(on ? .isSelected : [])
            }
        }
        .accessibilityElement(children: .contain).accessibilityLabel(model.spec.question)
    }

    @ViewBuilder private var actions: some View {
        switch model.page {
        case .welcome where model.arranging: EmptyView()
        case .welcome:
            if case .newer = model.found {
                quiet("Reemplazar") { model.begin() }.disabled(!model.canInstall)
                main("Abrir la que tengo") { model.open() }
            } else { main(label) { model.begin() }.disabled(!model.canInstall).opacity(model.canInstall ? 1 : 0.45) }
        case .installing: EmptyView()
        case .done: main(model.style.open) { model.open() }
        case .failed: main("Volver") { model.back() }
        }
    }
    private var label: String {
        switch model.found {
        case .nothing, .newer: model.style.install
        case .older: "Actualizar"
        case .same: "Instalar de nuevo"
        }
    }
    /// Going back to an older version is asked for by its own button.
    private var canDrag: Bool { if case .newer = model.found { false } else { true } }
    private var versionLine: String {
        switch model.found {
        case .nothing: model.version
        case .older(let there): "\(model.version), en lugar de la \(there)"
        case .same: "\(model.version), la misma que ya tienes"
        case .newer(let there): "\(model.version). Ya tienes una más nueva, la \(there)"
        }
    }
    private var folder: String {
        switch model.install.folder.path {
        case "/Applications": "Aplicaciones"
        case NSHomeDirectory() + "/Applications": "Aplicaciones, en tu carpeta de inicio"
        case let path: path
        }
    }

    private func fact(_ name: String, _ text: String) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 12) {
            Text(name).font(.system(size: 13, weight: .semibold)).foregroundStyle(accent).frame(width: 96, alignment: .leading)
            Text(text).font(.system(size: 13)).fixedSize(horizontal: false, vertical: true)
        }
        .accessibilityElement(children: .combine)
    }
    private func small(_ symbol: String, _ name: String, act: @escaping () -> Void) -> some View {
        Button(action: act) { Image(systemName: symbol).font(.system(size: 14, weight: .semibold)).frame(width: 30, height: 30).contentShape(Rectangle()) }
            .buttonStyle(QuietAct(look: look, square: true)).accessibilityLabel(name).help(name)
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
        configuration.label.font(.system(size: 15, weight: .bold)).foregroundStyle(Color(stage: look.go.text))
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
        configuration.label.font(.system(size: 14, weight: .medium)).foregroundStyle(Color(stage: look.ink))
            .padding(.horizontal, square ? 0 : 14).frame(height: square ? 30 : 40)
            .background(Color(stage: look.selected).opacity(configuration.isPressed ? 1 : over ? 0.85 : square ? 0 : 0.5), in: .rect(cornerRadius: look.radius))
            .onHover { over = $0 }
    }
}

private struct ChoiceAct: ButtonStyle {
    let look: StageLook, on: Bool
    @State private var over = false
    func makeBody(configuration: Configuration) -> some View {
        configuration.label.font(.system(size: 13, weight: on ? .bold : .medium)).foregroundStyle(Color(stage: look.ink))
            .padding(.horizontal, 12).frame(height: 28)
            .background(Color(stage: look.selected).opacity(on ? 1 : over ? 0.6 : 0), in: .rect(cornerRadius: look.radius))
            .overlay(RoundedRectangle(cornerRadius: look.radius).strokeBorder(Color(stage: on ? look.accent : look.line), lineWidth: on ? 1.5 : 1))
            .contentShape(Rectangle())
            .onHover { over = $0 }
    }
}
#endif
