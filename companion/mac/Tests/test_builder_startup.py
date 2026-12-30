#!/usr/bin/env python3
"""Exercise the actual Mac builder status getter without launching Violet.

Usage: python3 test_builder_startup.py /absolute/repository
When installed in companion/mac/Tests the repository root defaults to parents[3].
Uses only a temporary Foundation fixture and swiftc; no app/provider/device actions.
"""
from pathlib import Path
import subprocess,sys,tempfile
repo=Path(sys.argv[1]).resolve() if len(sys.argv)>1 else Path(__file__).resolve().parents[3]
va=repo/'companion/mac/VioletAgent'
host=(va/'HostModel.swift').read_text()
start=host.index('    private var macConversationBuilderChoice: AppBuilderChoice? {')
end=host.index('\n    }',start)+len('\n    }')
getter=host[start:end].replace('private var','var',1)
policy=(va/'LocalModelsStatus.swift').read_text();a=policy.index('enum CloudProviderDefault:');b=policy.index('struct LocalBuilderRuntimeSnapshot:',a)
fixture=r'''
import Foundation
struct AgentIsolation { static let defaults = UserDefaults(suiteName:"VioletBuilderStartupFixture-\(ProcessInfo.processInfo.processIdentifier)")! }
struct Model {var kind:String}
struct Store {var currentModel:Model?}
final class MacChat {
 static let shared=MacChat();var reads=0;var value="codex"
 var cloudPick:Model {reads += 1;return Model(kind:value)}
}
final class Host {
 var setup:Int?=nil;var reads=0;var model:Model?=Model(kind:"claude");var local=false;var localOnly=false
 func dependent(){precondition(setup != nil,"setup-dependent getter accessed during initialization");reads += 1}
 var chatStore:Store {dependent();return Store(currentModel:model)}
 var macChatAnswersLocally:Bool {dependent();return local}
 var isLocalOnlyMode:Bool {dependent();return localOnly}
// GETTER
}
@main enum Test {
 static func main(){
  let h=Host()
  precondition(h.macConversationBuilderChoice==nil && h.reads==0 && MacChat.shared.reads==0,"startup must return unavailable without reading dependencies")
  h.setup=1
  precondition(h.macConversationBuilderChoice == .claude,"initialized selection must use current conversation")
  precondition(MacChat.shared.reads==0,"selected conversation must not read fallback cloud")
  h.model=nil;h.local=true
  precondition(h.macConversationBuilderChoice == .local,"local conversation fallback")
  precondition(MacChat.shared.reads==0,"local fallback must not touch cloud pick")
  h.local=false;MacChat.shared.value="antigravity"
  precondition(h.macConversationBuilderChoice == .antigravity,"initialized cloud fallback")
  h.model=Model(kind:"claude");h.localOnly=true
  precondition(h.macConversationBuilderChoice == .local,"initialized local-only policy")
  h.localOnly=false;AgentIsolation.defaults.set(true,forKey:AppBuilderChoice.preferenceKey)
  precondition(h.macConversationBuilderChoice == .local,"explicit local builder preference")
  AgentIsolation.defaults.removeObject(forKey:AppBuilderChoice.preferenceKey)
  h.model=Model(kind:"bro")
  precondition(h.macConversationBuilderChoice==nil,"unsupported selection remains unavailable")
  print("PASS: actual startup getter skips all dependencies before setup; initialized selected/local/cloud/override/unavailable branches pass")
 }
}
'''
fixture=fixture.replace('// GETTER',getter)
with tempfile.TemporaryDirectory(prefix='violet-builder-startup-') as tmp:
 t=Path(tmp);(t/'Policy.swift').write_text('import Foundation\n'+policy[a:b]);(t/'Fixture.swift').write_text(fixture)
 subprocess.run(['swiftc','-parse-as-library',str(t/'Policy.swift'),str(t/'Fixture.swift'),'-o',str(t/'startup-fixture')],check=True)
 subprocess.run([str(t/'startup-fixture')],check=True,timeout=10)
