import Foundation

/// Durable metadata on the existing conversation card, never a second task store.
enum TaskLifecycle {
    enum Kind: String, Codable { case build, install, phone, voice }
    enum Status: String, Codable { case queued, running, waiting, completed, failed, interrupted, cancelled }
    enum NextStep: String, Codable { case start, wait, install, retry, reconcile, none }

    struct Record: Codable, Equatable, Identifiable {
        let id: String
        let attemptID: String
        let kind: Kind
        let owner: String
        let provider: String
        /// Nil when the runner did not report an exact model. Never infer it from today's picker.
        let model: String?
        private(set) var projectID: String?
        private(set) var revision: String?
        let target: String
        let dependency: String?
        /// Delivery retries can have a new attempt while still depending on the original checked build.
        let dependencyAttemptID: String?
        let retryOf: String?
        private(set) var status: Status
        private(set) var nextStep: NextStep
        private(set) var updated: Date

        init(id: String, attemptID: String, kind: Kind, owner: String, provider: String,
             model: String? = nil, projectID: String? = nil, revision: String? = nil,
             target: String, dependency: String? = nil, dependencyAttemptID: String? = nil, retryOf: String? = nil,
             status: Status = .queued, nextStep: NextStep = .start, updated: Date = Date()) {
            self.id = id; self.attemptID = attemptID; self.kind = kind; self.owner = owner
            self.provider = provider; self.model = model; self.projectID = projectID; self.revision = revision
            self.target = target; self.dependency = dependency; self.dependencyAttemptID = dependencyAttemptID; self.retryOf = retryOf
            self.status = status; self.nextStep = nextStep; self.updated = updated
        }

        var canRetry: Bool {
            nextStep != .reconcile && (status == .failed || status == .interrupted || status == .cancelled)
        }

        @discardableResult
        mutating func bind(projectID: String, revision: String?) -> Bool {
            guard self.projectID == nil || self.projectID == projectID else { return false }
            self.projectID = projectID
            if let revision { self.revision = revision }
            return true
        }

        /// A completed dependency must belong to this attempt; an older successful build is insufficient.
        func canStart(after tasks: [Record]) -> Bool {
            guard status == .queued || status == .waiting else { return false }
            guard let dependency else { return true }
            return tasks.contains {
                $0.id == dependency && $0.attemptID == (dependencyAttemptID ?? attemptID) && $0.status == .completed &&
                (kind != .install || ($0.kind == .build && $0.owner == owner && $0.projectID == projectID && $0.revision == revision))
            }
        }

        @discardableResult
        mutating func transition(to status: Status, nextStep: NextStep, at: Date = Date()) -> Bool {
            // A duplicate/late callback cannot revive a terminal task. Retry is a new explicit attempt.
            guard self.status != .completed && self.status != .cancelled && self.status != .interrupted && self.status != .failed else {
                return self.status == status
            }
            if self.status == status && self.nextStep == nextStep { return true }
            self.status = status; self.nextStep = nextStep; updated = at
            return true
        }

        func retry(attemptID: String, at: Date = Date()) -> Record? {
            guard canRetry, attemptID != self.attemptID else { return nil }
            return Record(id: id, attemptID: attemptID, kind: kind, owner: owner, provider: provider,
                model: model, projectID: projectID, revision: revision, target: target,
                dependency: dependency, dependencyAttemptID: kind == .install ? (dependencyAttemptID ?? self.attemptID) : dependencyAttemptID,
                retryOf: self.attemptID, updated: at)
        }

        /// Only an install owner with exact target/revision/attempt proof may resolve an uncertain result.
        @discardableResult
        mutating func reconcileInstalled(attemptID: String, target: String, revision: String, at: Date = Date()) -> Bool {
            guard kind == .install, self.attemptID == attemptID, self.target == target,
                  self.revision == revision, self.status != .cancelled else { return false }
            if self.status == .completed { return true }
            self.status = .completed; self.nextStep = .none; updated = at
            return true
        }

        /// An explicit negative reconciliation permits a later user-requested retry, never an automatic send.
        @discardableResult
        mutating func reconcileNotInstalled(attemptID: String, target: String, revision: String, at: Date = Date()) -> Bool {
            guard kind == .install, self.attemptID == attemptID, self.target == target,
                  self.revision == revision, self.status == .interrupted || self.status == .failed else { return false }
            self.status = .failed; self.nextStep = .retry; updated = at
            return true
        }

        func interrupted(at: Date = Date()) -> Record {
            guard status == .running || status == .queued else { return self }
            var value = self
            value.status = .interrupted
            value.nextStep = kind == .install ? .reconcile : .retry
            value.updated = at
            return value
        }
    }
}
