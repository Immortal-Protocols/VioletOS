import Foundation

extension PromotionService {
    /// A phone approval card can be gone even though the chat build succeeded
    /// in Preview. Keep these choices separate from installed app inventory.
    func pendingAppOffer(package: String, phone: String, chat: ChatFile) -> StagedPromotion? {
        guard let draft = latestPromotion(kind: .app, targetName: package),
              draft.state == .dismissed || draft.state == .failed, draft.targetPhoneKey == phone,
              let key = draft.chatOffer, key.package == package, key.phone == phone, key.owner == chat.id,
              let card = chat.cards.first(where: { $0.id == key.card }),
              card.needsReview != true, let path = draft.artifactPath,
              PreviewToolBuild.waitingForOffer(key, card: card,
                  artifactPath: URL(fileURLWithPath: path).resolvingSymlinksInPath().standardizedFileURL.path)
        else { return nil }
        return draft
    }

    /// Only a verified first delivery may retry without a prior installed
    /// digest. The caller checks both live inventories and always asks again
    /// on the phone. An update still requires the installed receipt.
    func retryFirstOffer(_ draft: StagedPromotion, phone: String, chat: ChatFile,
                         history: BuildCardHistory, support: URL) throws -> StagedPromotion {
        guard pendingAppOffer(package: draft.targetName, phone: phone, chat: chat) == draft,
              let key = draft.chatOffer, let id = UUID(uuidString: key.card),
              let (receipt, project) = history.verifiedReceipt(id: id, support: support, package: key.package),
              receipt.projectID.uuidString == key.project, receipt.checkpoint == key.revision,
              project.currentCheckpoint == key.revision, project.installedRevisions[phone] == nil,
              !receipt.preservedPendingSource, let path = draft.artifactPath,
              let bytes = try? Data(contentsOf: URL(fileURLWithPath: path), options: .mappedIfSafe),
              !bytes.isEmpty, AppBundleDelivery.hash(bytes) == receipt.artifactSHA256,
              let next = restageChatOffer(draft) else { throw BuildCardHistory.Failure.staleBuild }
        return next
    }
}
