// Stage 3 extension: live owner reads when the domain carries a
// drive id, canned Stage 1 data otherwise. The mode is per-domain
// and explicit in the log — canned is never a silent fallback for a
// misconfigured drive. Mutations run live through the owner's
// single queue with identity preconditions (create, modify,
// delete); every write path reconciles an unconfirmed submit
// before deciding on retry, and fails closed with
// `cannotSynchronize`, never a crash. Atomicity is NOT declared
// (no `NSExtensionFileProviderAppliesChangesAtomically` key):
// create-then-commit exposes an intermediary, documented in
// `LiveMutation.swift`. The owner-socket client arrives in Stage 2
// (Swift protocol client against the normative framing); the import
// surface stays within the owner boundary pinned by
// `fileprovider_swift_stays_within_the_owner_boundary`.

import FileProvider
import Foundation
import UniformTypeIdentifiers
import os

final class FileProviderExtension: NSObject, NSFileProviderReplicatedExtension {
    let domain: NSFileProviderDomain
    private let log = Logger(
        subsystem: "md.enesis.wyrd.fileprovider",
        category: "domain"
    )
    /// Ephemeral, local-only correlation id (T20): a random UUID for
    /// this extension instance, never a DriveId, device identity or
    /// protocol identity, and never sent anywhere. Detailed records
    /// from one extension instance carry the same value.
    private let sessionID = UUID().uuidString
    private lazy var diagnostics = DiagnosticRecorder(
        log: log, sessionID: sessionID,
        sink: DiagnosticsRecordSink.defaultSink())
    private let liveStore: LiveStore?

    required init(domain: NSFileProviderDomain) {
        self.domain = domain
        if let driveHex = SocketConfig.domainDrive(domain.identifier.rawValue) {
            let store = LiveStore(driveHex: driveHex, log: log)
            self.liveStore = store
            super.init()
            log.notice("live drive \(driveHex, privacy: .public)")
            probeLive(store: store)
        } else {
            self.liveStore = nil
            super.init()
            log.notice("canned mode: domain carries no drive id")
            probeCanned()
        }
    }

    private func probeLive(store: LiveStore) {
        let log = self.log
        let recorder = self.diagnostics
        let config = store.config
        let driveHex = store.driveHex
        let group = SocketConfig.groupIdentifier
        // Deployment facts for the structured record, captured before
        // the async probe: the container may exist even when the alias
        // or the connect fails.
        let container = SocketConfig.containerPath()
        let expected = container.map {
            SocketConfig.expectedAliasPath(container: $0, driveHex: driveHex)
        }
        let level = DiagnosticConfig.currentLevel()
        DispatchQueue.global(qos: .utility).async {
            do {
                let path = try config.socketPath()
                let outcome = SocketProbe.run(path: path)
                if outcome.isReachable {
                    log.notice("\(outcome.message, privacy: .public)")
                } else {
                    log.error("\(outcome.message, privacy: .public)")
                }
                // The path resolved; record it and the closed probe
                // class. `unreachable` is a transport fact, not a
                // synthesized deletion, and carries no error prose.
                recorder.recordResolution(level, facts: SocketResolutionFacts(
                    group: group, container: container, socketPath: path,
                    driveHex: driveHex,
                    failureClass: outcome.isReachable ? nil : DiagnosticStage.unreachable.rawValue))
            } catch let error as SocketConfigError {
                // Default-visible error text is unchanged. The
                // detailed sink gets the structured class instead of
                // a parse of that text.
                log.error("socket unresolvable: \(String(describing: error))")
                recorder.recordResolution(level, facts: SocketResolutionFacts(
                    group: group, container: container, socketPath: expected,
                    driveHex: driveHex, failureClass: error.failureClass))
            } catch {
                log.error("socket unresolvable: \(String(describing: error))")
            }
        }
    }

    private func probeCanned() {
        let log = self.log
        DispatchQueue.global(qos: .utility).async {
            guard let stub = SocketProbe.legacyStubPath() else {
                log.error("no group container for \(SocketProbe.groupIdentifier)")
                return
            }
            let outcome = SocketProbe.run(path: stub)
            if outcome.isReachable {
                log.notice("\(outcome.message, privacy: .public)")
            } else {
                log.error("\(outcome.message, privacy: .public)")
            }
        }
    }

    func invalidate() {
        // The store holds no persistent connection: every operation
        // opens its own, so invalidation owns no teardown.
    }

    func enumerator(
        for containerItemIdentifier: NSFileProviderItemIdentifier,
        request: NSFileProviderRequest
    ) throws -> NSFileProviderEnumerator {
        if containerItemIdentifier == .workingSet
            || containerItemIdentifier == .trashContainer
        {
            return EmptyEnumerator()
        }
        if let liveStore {
            return LiveEnumerator(
                container: containerItemIdentifier,
                store: liveStore,
                log: log
            )
        }
        return CannedEnumerator(container: containerItemIdentifier)
    }

    func item(
        for identifier: NSFileProviderItemIdentifier,
        request: NSFileProviderRequest,
        completionHandler: @escaping (NSFileProviderItem?, Error?) -> Void
    ) -> Progress {
        guard let liveStore else {
            CannedLookup.item(for: identifier, completionHandler: completionHandler)
            return Progress()
        }
        do {
            completionHandler(try liveStore.item(for: identifier), nil)
        } catch let error as LiveStoreError {
            completionHandler(nil, nsError(for: error))
        } catch {
            log.error("unexpected item failure: \(String(describing: error))")
            completionHandler(nil, NSFileProviderError(.cannotSynchronize))
        }
        return Progress()
    }

    func fetchContents(
        for itemIdentifier: NSFileProviderItemIdentifier,
        version requestedVersion: NSFileProviderItemVersion?,
        request: NSFileProviderRequest,
        completionHandler: @escaping (URL?, NSFileProviderItem?, Error?) -> Void
    ) -> Progress {
        guard let liveStore else {
            CannedLookup.fetchContents(
                for: itemIdentifier,
                completionHandler: completionHandler
            )
            return Progress()
        }
        do {
            let (bytes, item) = try liveStore.contents(for: itemIdentifier)
            let url = FileManager.default.temporaryDirectory
                .appendingPathComponent("wyrd-\(UUID().uuidString).bin")
            try bytes.write(to: url)
            completionHandler(url, item, nil)
        } catch let error as LiveStoreError {
            completionHandler(nil, nil, nsError(for: error))
        } catch {
            log.error("unexpected hydration failure: \(String(describing: error))")
            completionHandler(nil, nil, NSFileProviderError(.cannotSynchronize))
        }
        return Progress()
    }

    func createItem(
        basedOn itemTemplate: NSFileProviderItem,
        fields: NSFileProviderItemFields,
        contents url: URL?,
        options: NSFileProviderCreateItemOptions = [],
        request: NSFileProviderRequest,
        completionHandler: @escaping (
            NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?
        ) -> Void
    ) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        let gate = SingleCompletion()
        // Record-only cancellation: the driver checks before every
        // socket write, so a cancel wins exactly when nothing was
        // sent; a terminal answer always owns the completion, even
        // if a cancel arrived mid-flight. The one exception is the
        // create-then-commit intermediary: a cancel between
        // CreateFile and its CommitFile aborts with the empty file
        // left behind (documented at the commit call site).
        let cancel = MutationCancel()
        progress.cancellationHandler = {
            cancel.request()
        }
        guard let liveStore else {
            gate.fire {
                completionHandler(nil, [], false, NSFileProviderError(.cannotSynchronize))
            }
            return progress
        }
        let domain = self.domain
        let log = self.log
        let diagnostics = self.diagnostics
        // Read at the callback boundary (T20): the level applies to
        // this operation; work already in flight keeps its own.
        let level = DiagnosticConfig.currentLevel()
        DispatchQueue.global(qos: .userInitiated).async {
            if cancel.isRequested {
                let error = userCancelledError()
                diagnostics.record(level, .createItem, .cancelled,
                                   item: itemTemplate, error: error)
                gate.fire {
                    completionHandler(nil, [], false, error)
                }
                return
            }
            // Which stage the owner-backed path reached; the catch
            // blocks below report it instead of a guessed operation.
            var stage: DiagnosticStage = .mutation
            do {
                // `.DS_Store` is excluded where the platform
                // supports it (macOS 13+, our floor) instead of
                // authoring a junk entry; anything else the owner
                // refuses fails per item, never the extension.
                if itemTemplate.filename == ".DS_Store" {
                    let error = NSFileProviderError(.excludedFromSync)
                    diagnostics.record(level, .createItem, .excluded,
                                       item: itemTemplate, error: error)
                    gate.fire {
                        completionHandler(nil, [], false, error)
                    }
                    return
                }
                // Symlink authoring does not exist: refuse closed for
                // a genuine link template. A regular cross-provider
                // import can carry a stale `symlinkTargetPath` beside
                // an ordinary content type; that case is authored as
                // a normal file from its staged contents instead of
                // returning -2005. The whole gate lives in
                // `TemplatePolicy` so the Harness can pin it; the
                // constant error line stays the default surface and
                // detailed mode adds the decision inputs as fields.
                // The SDK declares this as an optional protocol
                // property (String??); flatten it before the gate.
                let symlinkTarget = itemTemplate.symlinkTargetPath.flatMap { $0 }
                let templateDisposition = TemplatePolicy.disposition(
                    contentType: itemTemplate.contentType,
                    symlinkTarget: symlinkTarget)
                if case .refuseSymlinkAuthoring = templateDisposition {
                    log.error("symlink creation refused (no symlink authoring)")
                    let error = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(
                        level, .createItem, .symlinkTemplate,
                        item: itemTemplate,
                        options: DiagnosticFields.createOptionNames(options),
                        stagedContents: url != nil,
                        symlinkTarget: symlinkTarget, error: error)
                    gate.fire {
                        completionHandler(nil, [], false, error)
                    }
                    return
                }
                // No trash namespace: creating directly under trash
                // is a semantic mismatch (Wyrd has no trash or
                // recovery model), never a synthesized entry.
                if itemTemplate.parentItemIdentifier == .trashContainer {
                    log.error("creation under trash refused (no trash model)")
                    let error = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .createItem, .trashRefused,
                                       item: itemTemplate, error: error)
                    gate.fire {
                        completionHandler(nil, [], false, error)
                    }
                    return
                }
                // `MayAlreadyExist` (replay/import) and
                // `DeletionConflicted` (local edit vs disk delete)
                // take the normal path: the owner's
                // AlreadyExists/NotFound refusals are authoritative,
                // never an adapter-side merge.
                let created: LiveItem
                if itemTemplate.contentType == .folder {
                    created = try liveStore.createDirectory(
                        parent: itemTemplate.parentItemIdentifier,
                        name: itemTemplate.filename,
                        cancel: cancel)
                } else {
                    // Empty files are supported: no contents means
                    // CreateFile alone, never a fabricated byte. The
                    // staged size is checked before loading, so an
                    // oversize file refuses without materializing.
                    stage = .stagedContentsRead
                    let data = try Self.stagedOptionalContents(at: url, log: log)
                    stage = .mutation
                    created = try liveStore.createFile(
                        parent: itemTemplate.parentItemIdentifier,
                        name: itemTemplate.filename,
                        contents: data,
                        cancel: cancel)
                }
                gate.fire {
                    completionHandler(created, [], false, nil)
                    diagnostics.record(
                        level, .createItem, .completed, item: created,
                        options: DiagnosticFields.createOptionNames(options),
                        stagedContents: url != nil, succeeded: true)
                    signalWorkingSet(domain: domain, log: log)
                }
            } catch let error as LiveStoreError {
                gate.fire {
                    let providerError = Self.mutationError(
                        for: error, what: "create", log: log)
                    diagnostics.record(
                        level, .createItem, stage, item: itemTemplate,
                        options: DiagnosticFields.createOptionNames(options),
                        stagedContents: url != nil,
                        error: providerError, storeError: error)
                    completionHandler(nil, [], false, providerError)
                }
            } catch {
                gate.fire {
                    // Keep the implicit caught `error` for the
                    // default-visible line: it is the failure that
                    // actually happened. The synthesized value is
                    // only what we return and record at the boundary.
                    let providerError = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .createItem, stage,
                                       item: itemTemplate, error: providerError)
                    log.error("unexpected create failure: \(String(describing: error))")
                    completionHandler(nil, [], false, providerError)
                }
            }
        }
        return progress
    }

    func modifyItem(
        _ item: NSFileProviderItem,
        baseVersion: NSFileProviderItemVersion,
        changedFields: NSFileProviderItemFields,
        contents newContents: URL?,
        options: NSFileProviderModifyItemOptions = [],
        request: NSFileProviderRequest,
        completionHandler: @escaping (
            NSFileProviderItem?, NSFileProviderItemFields, Bool, Error?
        ) -> Void
    ) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        let gate = SingleCompletion()
        let cancel = MutationCancel()
        progress.cancellationHandler = {
            cancel.request()
        }
        guard let liveStore else {
            gate.fire {
                completionHandler(nil, [], false, NSFileProviderError(.cannotSynchronize))
            }
            return progress
        }
        let domain = self.domain
        let log = self.log
        let diagnostics = self.diagnostics
        let level = DiagnosticConfig.currentLevel()
        let optionNames = DiagnosticFields.modifyOptionNames(options)
        DispatchQueue.global(qos: .userInitiated).async {
            if cancel.isRequested {
                let error = userCancelledError()
                diagnostics.record(level, .modifyItem, .cancelled,
                                   item: item, options: optionNames, changedFields: changedFields,
                                   error: error)
                gate.fire {
                    completionHandler(nil, [], false, error)
                }
                return
            }
            var stage: DiagnosticStage = .itemLookup
            do {
                // Trash has no namespace here: reparenting into
                // trash is permanent-delete semantics the owner does
                // not have, so it fails closed instead of retiring
                // an identity into a recovery model that cannot
                // restore it.
                if changedFields.contains(.parentItemIdentifier),
                    item.parentItemIdentifier == .trashContainer
                {
                    log.error("trash move refused (no trash model)")
                    let error = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .modifyItem, .trashRefused,
                                       item: item, options: optionNames, changedFields: changedFields,
                                       error: error)
                    gate.fire {
                        completionHandler(nil, [], false, error)
                    }
                    return
                }
                // Read once: the item, base, and token share one
                // lookup, and the commit below sends that same base
                // and token — never a re-read one. A remote edit
                // landing between the check and the submit therefore
                // meets the owner's refusal (Stale/StaleEntry)
                // instead of being overwritten. No merge, no retry
                // on a newer base: fail closed and let the system
                // re-drive the change.
                let checked = try liveStore.mutationItem(for: item.itemIdentifier)
                stage = .baseVersionMismatch
                if !Self.baseVersionMatches(baseVersion, current: checked.item) {
                    log.error("base version mismatch, refusing without overwrite")
                    let error = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .modifyItem, stage,
                                       item: item, options: optionNames, changedFields: changedFields,
                                       error: error)
                    gate.fire {
                        completionHandler(nil, [], false, error)
                    }
                    return
                }
                // Whole-content replacement only, plus rename/move.
                // Fields the owner has no representation for (dates
                // and the like) are reported back as still pending
                // rather than claimed or silently dropped.
                let supported: NSFileProviderItemFields = [.filename, .parentItemIdentifier, .contents]
                let pending = changedFields.subtracting(supported)
                var result = checked.item
                var resultPath = checked.path
                var resultParent = checked.parent
                if changedFields.contains(.filename) || changedFields.contains(.parentItemIdentifier) {
                    stage = .rename
                    result = try liveStore.rename(
                        identifier: item.itemIdentifier,
                        newParent: item.parentItemIdentifier,
                        newName: item.filename,
                        expectedToken: checked.token,
                        cancel: cancel)
                    resultPath = result.relativePath
                    resultParent = result.parentItemIdentifier
                }
                if changedFields.contains(.contents) {
                    guard let base = checked.base else {
                        // Only files take content writes; the
                        // mutation surface already refused symlinks
                        // and legacy rows, so this is a directory
                        // with a contents flag — fail closed.
                        log.error("content change on a non-file refused")
                        let error = NSFileProviderError(.cannotSynchronize)
                        diagnostics.record(level, .modifyItem, .contentOnNonFile,
                                           item: item, options: optionNames, changedFields: changedFields,
                                           error: error)
                        gate.fire {
                            completionHandler(nil, [], false, error)
                        }
                        return
                    }
                    guard let stagedURL = newContents else {
                        // A content change with no staged bytes is
                        // not fabricable: fail the item closed.
                        log.error("content change without staged contents refused")
                        let error = NSFileProviderError(.cannotSynchronize)
                        diagnostics.record(level, .modifyItem, .missingStagedContents,
                                           item: item, options: optionNames, changedFields: changedFields,
                                           stagedContents: false, error: error)
                        gate.fire {
                            completionHandler(nil, [], false, error)
                        }
                        return
                    }
                    stage = .stagedContentsRead
                    let data = try Self.stagedContents(at: stagedURL, log: log)
                    stage = .contentWrite
                    result = try liveStore.writeContent(
                        path: resultPath, parent: resultParent, data: data,
                        base: base, token: checked.token, cancel: cancel)
                }
                gate.fire {
                    completionHandler(result, pending, false, nil)
                    diagnostics.record(
                        level, .modifyItem, .completed, item: result,
                        options: optionNames, changedFields: changedFields,
                        stagedContents: newContents != nil, succeeded: true)
                    signalWorkingSet(domain: domain, log: log)
                }
            } catch let error as LiveStoreError {
                gate.fire {
                    let providerError = Self.mutationError(
                        for: error, what: "modify", log: log)
                    diagnostics.record(
                        level, .modifyItem, stage, item: item,
                        options: optionNames, changedFields: changedFields,
                        stagedContents: newContents != nil,
                        error: providerError, storeError: error)
                    completionHandler(nil, [], false, providerError)
                }
            } catch {
                gate.fire {
                    // Keep the implicit caught `error` for the
                    // default-visible line; the synthesized value is
                    // only what we return and record.
                    let providerError = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .modifyItem, stage,
                                       item: item, options: optionNames, changedFields: changedFields,
                                       error: providerError)
                    log.error("unexpected modify failure: \(String(describing: error))")
                    completionHandler(nil, [], false, providerError)
                }
            }
        }
        return progress
    }

    func deleteItem(
        identifier: NSFileProviderItemIdentifier,
        baseVersion: NSFileProviderItemVersion,
        options: NSFileProviderDeleteItemOptions = [],
        request: NSFileProviderRequest,
        completionHandler: @escaping (Error?) -> Void
    ) -> Progress {
        let progress = Progress(totalUnitCount: 1)
        let gate = SingleCompletion()
        let cancel = MutationCancel()
        progress.cancellationHandler = {
            cancel.request()
        }
        guard let liveStore else {
            gate.fire {
                completionHandler(NSFileProviderError(.cannotSynchronize))
            }
            return progress
        }
        let domain = self.domain
        let log = self.log
        let diagnostics = self.diagnostics
        let level = DiagnosticConfig.currentLevel()
        DispatchQueue.global(qos: .userInitiated).async {
            if cancel.isRequested {
                let error = userCancelledError()
                diagnostics.record(level, .deleteItem, .cancelled, error: error)
                gate.fire { completionHandler(error) }
                return
            }
            do {
                // Permanent delete: `allowsTrashing` is never
                // advertised, so this is the only delete path. An
                // already-absent entry reports success (deleted
                // remotely); the token precondition keeps a
                // same-path replacement safe. No baseVersion check:
                // a content change on the same entry does not
                // invalidate the user's delete of that entry.
                // The callback exposes no item or parent, so the
                // structured record carries operation, stage,
                // options and error; a content id is not emitted
                // without the explicit justification T20 requires.
                try liveStore.delete(identifier: identifier, cancel: cancel)
                gate.fire {
                    completionHandler(nil)
                    diagnostics.record(
                        level, .deleteItem, .completed,
                        options: DiagnosticFields.deleteOptionNames(options),
                        succeeded: true)
                    signalWorkingSet(domain: domain, log: log)
                }
            } catch let error as LiveStoreError {
                if case .notFound = error {
                    gate.fire {
                        completionHandler(nil)
                        diagnostics.record(
                            level, .deleteItem, .completed,
                            options: DiagnosticFields.deleteOptionNames(options),
                            storeError: error, succeeded: true)
                    }
                    return
                }
                gate.fire {
                    let providerError = Self.mutationError(
                        for: error, what: "delete", log: log)
                    diagnostics.record(
                        level, .deleteItem, .mutation,
                        options: DiagnosticFields.deleteOptionNames(options),
                        error: providerError, storeError: error)
                    completionHandler(providerError)
                }
            } catch {
                gate.fire {
                    // Keep the implicit caught `error` for the
                    // default-visible line; the synthesized value is
                    // only what we return and record.
                    let providerError = NSFileProviderError(.cannotSynchronize)
                    diagnostics.record(level, .deleteItem, .mutation,
                                       error: providerError)
                    log.error("unexpected delete failure: \(String(describing: error))")
                    completionHandler(providerError)
                }
            }
        }
        return progress
    }

    private func nsError(for error: LiveStoreError) -> Error {
        switch error {
        case .notFound:
            return NSFileProviderError(.noSuchItem)
        case .sync:
            return NSFileProviderError(.cannotSynchronize)
        case .refused(let code, let message):
            return nsErrorForMutation(
                code: code, message: message, what: "read", log: log)
        case .cancelled:
            return userCancelledError()
        case .temporary:
            return NSFileProviderError(.serverUnreachable)
        }
    }

    /// Render a mutation `LiveStoreError` at the write boundary.
    /// `cancelled` renders the Cocoa cancel error (an `NSError`,
    /// not a File Provider code — the header names the code, and
    /// the domain matters), so the return is the `Error`
    /// existential, not the File Provider error type.
    static func mutationError(
        for error: LiveStoreError, what: String, log: Logger
    ) -> Error {
        switch error {
        case .notFound:
            return NSFileProviderError(.noSuchItem)
        case .sync(let message):
            log.error("mutation \(what) failed: \(message, privacy: .public)")
            return NSFileProviderError(.cannotSynchronize)
        case .refused(let code, let message):
            return nsErrorForMutation(
                code: code, message: message, what: what, log: log)
        case .cancelled:
            return userCancelledError()
        case .temporary(let message):
            log.error("mutation \(what) unavailable: \(message, privacy: .public)")
            return NSFileProviderError(.serverUnreachable)
        }
    }

    /// Read staged file contents for a mutation. The staged size is
    /// checked before loading, so an oversize file refuses without
    /// materializing tens of megabytes.
    static func stagedContents(at url: URL, log: Logger) throws -> Data {
        do {
            let values = try url.resourceValues(forKeys: [.fileSizeKey])
            if let size = values.fileSize, UInt64(size) > UInt64(LiveStore.maxContentBytes) {
                throw LiveStoreError.sync(
                    "content exceeds the 32 MiB bound; save a smaller file")
            }
            return try Data(contentsOf: url)
        } catch let error as LiveStoreError {
            throw error
        } catch {
            log.error("cannot read staged contents: \(String(describing: error))")
            throw LiveStoreError.sync("cannot read staged contents")
        }
    }

    /// Read optional staged contents: a `nil` URL means empty, never
    /// a fabricated byte.
    static func stagedOptionalContents(at url: URL?, log: Logger) throws -> Data? {
        guard let url else { return nil }
        return try stagedContents(at: url, log: log)
    }

    /// Whether the disk's base version still describes the owner's
    /// current item. A first-sync base (never known in sync) skips
    /// the check — the owner precondition remains authoritative.
    /// Otherwise the per-entry facts (size plus the token and
    /// content digest carried in the version) must match. The
    /// serving generation and revision are deliberately excluded:
    /// they move with every commit anywhere, so comparing them
    /// would fail closed on unrelated writes. A same-size remote
    /// edit changes the digest, so it fails here; a race between
    /// this check and the submit — same facts at check time, moved
    /// after — meets the owner's content-base refusal instead.
    /// Report versions (`wyrd-conflict-v1:`) never match an entry
    /// version: reports are read-only, so a modify built on one
    /// fails closed without overwriting.
    static func baseVersionMatches(
        _ base: NSFileProviderItemVersion, current: NSFileProviderItem
    ) -> Bool {
        if base.contentVersion == NSFileProviderItemVersion.beforeFirstSyncComponent {
            return true
        }
        guard let disk = versionFacts(base.contentVersion),
            let currentVersion = current.itemVersion,
            let live = versionFacts(currentVersion.contentVersion)
        else {
            return false
        }
        return disk == live
    }

    /// Split a `wyrd-cv3` (or legacy `wyrd-cv2`/`wyrd-cv1`)
    /// content version into the per-entry facts: the size and the
    /// content tag. `cv3` carries a fixed-size digest of the
    /// token-plus-content tail (the raw tail is unbounded and would
    /// breach the 128-byte version bound); `cv2` carries the raw
    /// tail, normalized here through the same digest so a cached
    /// `cv2` base still matches its `cv3` successor when the entry
    /// is unchanged. `cv1` carries the old identity tag and never
    /// equals a newer fact — cached `cv1` bases mismatch once and
    /// heal on the next enumeration. Anything else — a foreign
    /// format, a truncated version — parses to nothing and fails
    /// the match, never the parse.
    static func versionFacts(_ contentVersion: Data) -> (size: String, rest: String)? {
        guard let raw = String(data: contentVersion, encoding: .utf8) else {
            return nil
        }
        for prefix in ["wyrd-cv3:", "wyrd-cv2:", "wyrd-cv1:"] as [String] {
            if raw.hasPrefix(prefix) {
                let parts = raw.dropFirst(prefix.count).split(
                    separator: ":", maxSplits: 3, omittingEmptySubsequences: false
                ).map(String.init)
                guard parts.count == 4 else { return nil }
                if prefix == "wyrd-cv2:" {
                    // The `cv2` tail is the exact `token:content`
                    // string `cv3` digests, so hashing it reproduces
                    // the `cv3` fact for unchanged entries.
                    return (parts[2], conflictDigestHex(parts[3]))
                }
                return (parts[2], parts[3])
            }
        }
        return nil
    }
}
