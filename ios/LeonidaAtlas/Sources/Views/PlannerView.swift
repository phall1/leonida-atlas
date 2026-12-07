import SwiftUI

/// "What can I do?": what each story chapter opens up, ranked, from the planner.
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
                    .listRowInsets(EdgeInsets(top: 4, leading: 0, bottom: 4, trailing: 0))
            } footer: {
                Text("Where you are in the story. The planner shows what is open by then, with the evidence.")
            }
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
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadPlan(chapter) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle("What can I do?")
        .navigationBarTitleDisplayMode(.inline)
        .task(id: chapter) { await model.loadPlan(chapter) }
    }

    private func chapterPicker(_ current: Int) -> some View {
        HStack(spacing: 6) {
            ForEach(1...5, id: \.self) { n in
                Button {
                    withAnimation(.snappy(duration: 0.3)) { model.setChapter(n) }
                } label: {
                    VStack(spacing: 0) {
                        Text("Chapter").font(.caption2.weight(.semibold)).opacity(0.7)
                        Text("\(n)").font(.system(.title3, design: .rounded, weight: .heavy))
                    }
                    .frame(maxWidth: .infinity, minHeight: 54)
                    .foregroundStyle(n == current ? Theme.ink : .primary)
                    .background {
                        if n == current {
                            Capsule().fill(Intent.plan.color.gradient).matchedGeometryEffect(id: "chapter", in: pill)
                        }
                    }
                    .contentShape(.capsule)
                }
                .buttonStyle(.plain)
                .accessibilityLabel("Chapter \(n)")
                .accessibilityAddTraits(n == current ? .isSelected : [])
            }
        }
        .padding(5)
        .glassEffect(.regular, in: .capsule)
    }

    private func candidate(_ c: PlannerCandidate, kind: String) -> some View {
        let gate = c.gates.first { $0.status != "met" }
        return NavigationLink(value: Screen.entity(c.id)) {
            HStack(spacing: 12) {
                VStack(alignment: .leading, spacing: 3) {
                    Text(c.name).font(.body.weight(.semibold)).lineLimit(1)
                    if let gate {
                        Label(gate.requirement, systemImage: gate.status == "unmet" ? "lock.fill" : "questionmark.circle")
                            .font(.footnote)
                            .foregroundStyle(gate.status == "unmet" ? Color.orange : .secondary)
                            .lineLimit(2)
                    } else {
                        Label("Open to you", systemImage: "checkmark.seal.fill").font(.footnote).foregroundStyle(.green)
                    }
                }
                Spacer(minLength: 8)
                if let value = Planner.value(kind, c) {
                    Text(value).font(.system(.subheadline, design: .rounded, weight: .bold).monospacedDigit()).foregroundStyle(Intent.plan.color)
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
