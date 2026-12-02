import QtQuick
import "../../../../core"
import "../../blocks"
import "../.."
import ".."

// The inline check of PK1 and PN1 with `verify`: the PIN of
// the chosen account when it has one, else its master password; the link
// at the end switches. take() hands it over once.
//   account: the account it is for; pin: that account has a PIN
//   error;   take() → {secret, method}; accepted()
SecretField {
    id: root

    property string account: ""
    property bool pin: false
    property bool usePin: pin

    onPinChanged: usePin = pin

    icon: usePin ? "pin" : "password"
    placeholder: (usePin ? "PIN for " : "Master password for ") + account
    link: pin ? (usePin ? "Master password" : "PIN") : ""
    onLinkClicked: {
        usePin = !usePin;
        input.forceActiveFocus();
    }

    function proof(): var {
        const method = usePin ? "pin" : "password";
        return {
            secret: take(),
            method: method
        };
    }
}
