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
            } header: {
                Text("Your chapter")
            } footer: {
                Text("The planner shows what is open by then, with the evidence for each lock.")
            }
            .listRowBackground(Theme.raised)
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
                    .listRowBackground(Theme.raised)
                }
            case let .failed(error):
                FailureView(error: error) { await model.loadPlan(chapter) }
            default:
                LoadingRows()
            }
        }
        .sheetList()
        .navigationTitle("What can I do?")
        .navigationBarTitleDisplayMode(.large)
        .task(id: chapter) { await model.loadPlan(chapter) }
    }

    /// Chapters as numerals on a rule; an accent bar slides under the one you're on.
    private func chapterPicker(_ current: Int) -> some View {
        HStack(spacing: 0) {
            ForEach(1...5, id: \.self) { n in
                Button {
                    withAnimation(.snappy(duration: 0.3)) { model.setChapter(n) }
                } label: {
                    VStack(spacing: 6) {
                        Text("\(n)")
                            .display(28, weight: n == current ? 850 : 500, width: 112, relativeTo: .title2)
                            .foregroundStyle(n == current ? Color.white : Color.white.opacity(0.4))
                        ZStack {
                            Rectangle().fill(Theme.rule).frame(height: 1)
                            if n == current {
                                Rectangle().fill(Theme.accent).frame(height: 3).matchedGeometryEffect(id: "chapter", in: pill)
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
                    Text(value).font(.subheadline.weight(.semibold).monospacedDigit()).foregroundStyle(Theme.accent)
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
