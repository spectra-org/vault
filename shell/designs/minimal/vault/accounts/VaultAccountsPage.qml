pragma ComponentBehavior: Bound

import QtQuick
import "../../../../core"
import "../../../../modules/vault"
import "../../accounts"
import "../.."
import ".."

// The vault's accounts page (the accounts kit's page, as
// music's, the calendar's and home's): the accounts on the left (unlocked
// green, locked quiet, sign-in needed red), the selected one's detail or
// the add / sign-in steps on the right.
//   pinFor: open the detail's PIN entry for this account (after the add
//           steps' "Set a PIN")
AccountsPage {
    id: root

    property string pinFor: ""

    provider: VaultAccounts
    addHint: "Bitwarden, Vaultwarden"
    backSize: "sm"
    listWidth: VaultLook.accountList
    narrowAt: VaultLook.accountsNarrow

    detail: Component {
        VaultAccountDetail {
            account: root.account
            pinOpen: root.pinFor !== "" && root.pinFor === (root.account?.name ?? "")
            onSignInAgain: root.again = root.account?.name ?? ""
            onPinClosed: root.pinFor = ""
        }
    }
    add: Component {
        VaultAccountAdd {
            again: root.again !== "" ? VaultAccounts.find(root.again) : null
            onFinished: (name, pin) => {
                root.pinFor = pin ? name : "";
                root.finished(name);
            }
            onCancelled: root.cancelled()
        }
    }
}
