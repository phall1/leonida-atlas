import SwiftUI

/// Plan by chapter: what each story chapter opens up, ranked, from the planner.
struct PlannerView: View {
    @Environment(AppModel.self) private var model
    @Environment(\.cards) private var cards
    @Namespace private var pill

    var body: some View {
        let chapter = model.chapter
        List {
            Section {
                chapterPicker(chapter)
                    .listRowBackground(Color.clear)
                    .listRowInsets(EdgeInsets(top: 4, leading: 20, bottom: 8, trailing: 20))
                    .listRowSeparator(.hidden)
            } header: {
                Text("Your chapter")
            } footer: {
                Text("The planner shows what is open by then, with the evidence for each lock.")
            }
            .listRowBackground(Theme.asphalt)
            switch model.plans[chapter] ?? .idle {
            case let .loaded(plan):
                ForEach(plan.sections.filter { !$0.candidates.isEmpty }) { section in
                    Section {
                        ForEach(section.candidates) { c in candidate(c, kind: section.kind) }
                    } header: {
                        Label(Planner.title(section.kind), systemImage: Planner.symbol(section.kind))
                    } footer: {
                        Text(section.note).lineLimit(3)
                    }
                    .listRowBackground(Theme.asphalt)
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadPlan(chapter) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle(Intent.plan.title)
        .navigationBarTitleDisplayMode(.large)
        .task(id: chapter) { await model.loadPlan(chapter) }
    }

    /// Chapters as numerals on a rule; an accent bar slides under the one you're on.
    private func chapterPicker(_ current: Int) -> some View {
        HStack(spacing: 0) {
            ForEach(1...5, id: \.self) { n in
                Button {
                    withAnimation(Motion.small) { model.setChapter(n) }
                } label: {
                    VStack(spacing: 6) {
                        Text("\(n)")
                            .display(28, relativeTo: .title2)
                            .foregroundStyle(n == current ? Theme.bleach : Theme.salt)
                        ZStack {
                            Rectangle().fill(Theme.rule).frame(height: 1)
                            if n == current {
                                Rectangle().fill(Theme.sodium).frame(height: 3).matchedGeometryEffect(id: "chapter", in: pill)
                            }
                        }
                        .frame(height: 3)
                    }
                    .frame(maxWidth: .infinity, minHeight: 52)
                    .contentShape(.rect)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Chapter \(n)")
                .accessibilityAddTraits(n == current ? .isSelected : [])
            }
        }
        .padding(.horizontal, 16)
    }

    private func candidate(_ c: PlannerCandidate, kind: String) -> some View {
        let gate = c.gates.first { $0.status != "met" }
        return NavigationLink(value: Screen.entity(c.id)) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(c.name).font(.body.weight(.semibold)).lineLimit(1)
                    if let gate {
                        Label(gate.requirement, systemImage: gate.status == "unmet" ? "lock" : "questionmark.circle")
                            .font(.footnote)
                            .foregroundStyle(gate.status == "unmet" ? Color(hex: Theme.Tone.clay) : .secondary)
                            .lineLimit(2)
                    } else {
                        Label("Open to you", systemImage: "checkmark.seal").font(.footnote).foregroundStyle(Theme.found)
                    }
                }
                Spacer(minLength: 8)
                if let value = Planner.value(kind, c) {
                    Text(value).display(20, relativeTo: .headline).foregroundStyle(Theme.bleach)
                }
            }
        }
        .cardSource(.entity(c.id), in: cards)
        .contextMenu {
            if let url = URL(string: c.url) { ShareLink(item: url, subject: Text(c.name)) }
            Button("Copy name", systemImage: "doc.on.doc") { UIPasteboard.general.string = c.name }
        } preview: {
            EntityPeekView(id: c.id, fallbackName: c.name).environment(model)
        }
    }
}
