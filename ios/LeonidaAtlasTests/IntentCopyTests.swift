import Testing
@testable import LeonidaAtlas

/// The four answers in plain words, as the sheet's suggestions and the screens' titles.
@Suite("Intent copy")
struct IntentCopyTests {
    @Test func titlesArePlain() {
        #expect(Intent.allCases.map(\.title) == ["Fastest cars", "Robbery targets", "Flamingos", "Plan by chapter"])
    }

    @Test func suggestionsReadAsTheirTitles() {
        #expect(Intent.allCases.map { $0.suggestion(found: 12) } == ["Fastest cars", "Robbery targets", "Flamingos (12/125)", "Plan by chapter"])
        #expect(Intent.flamingos.suggestion(found: 0) == "Flamingos (0/125)")
    }
}
