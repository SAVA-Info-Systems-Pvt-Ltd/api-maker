// https://florianmaxim.medium.com/writing-a-basic-encryption-decryption-command-line-tool-in-javascript-from-scratch-vigen%C3%A8re-b69aebffd3fe
class InsertDustInString {
    public ALPHABET: string; // `rasctquvdwbjxlkeymhnziogpfEAFBGMQNPOCRHJSLKTIZUYVXWD!@#$%^&*()_+=-|]}[{'";:/?.>,<1325849760`;
    public keyword: string; // `cDtcvhPKeWVKZ4ZN45AiNhM45Ppyrzb`;

    addDust(plaintext) {
        let ciphertext = '';

        let j = 0;
        for (let i = 0; i < plaintext.length; i++) { /* Iterate our plaintext-character by character. */
            const inputCharacter = plaintext[i]; /* Store our current plaintext character.  */
            const inputCharacterIndex = this.ALPHABET.indexOf(inputCharacter); /* Store its index in the alphabet.       */

            if (inputCharacterIndex === -1) { /* If our current plaintext character is not included in the alphabet  */
                ciphertext += inputCharacter; /* directly add it to our ciphertext. Since we are not encrypting      */
                continue; /* it anyway, we can directly move on with the next character.        */
            }

            const keywordCharacter = this.keyword[j]; /* Our current keyword character.    */
            const keywordCharacterIndex = this.ALPHABET.indexOf(keywordCharacter); /* It's index in the alphabet.       */

            const indicesSum = inputCharacterIndex + keywordCharacterIndex; /* We add both indices.         */

            const cipherCharacterIndex = indicesSum % this.ALPHABET.length; /* If it's greater than the length of     */
            /* the alphabet we subtract its length.  */

            const cipherTextCharacter = this.ALPHABET[cipherCharacterIndex]; /* We map the alphabet's letter to this index. */

            // console.log(`${plaintext[i]}(${inputCharacterIndex}) + ${this.keyword[j]}(${keywordCharacterIndex}) = ${inputCharacterIndex + keywordCharacterIndex} % 26 = ${cipherCharacterIndex} => ${cipherTextCharacter}`);

            j = j === this.keyword.length - 1 ? 0 : j + 1; /* If we reached the keyword's end start again      */
            /* from the beginning by setting its pointer to 0. */

            ciphertext += cipherTextCharacter; /* Finally add our current ciphertext character to our ciphertext. */
        }

        return ciphertext;
    }

    removeDust(dustedText) {
        if (!dustedText) return '';
        let plaintext = '';

        let j = 0;
        for (let i = 0; i < dustedText.length; i++) { /* Iterate our dustedText- character by character. */
            const ciphertextCharacter = dustedText[i]; /* Store our current plaintext character. */
            const ciphertextCharacterIndex = this.ALPHABET.indexOf(ciphertextCharacter); /* Store it's index in the alphabet.      */

            if (ciphertextCharacterIndex === -1) { /* If our current dustedText character is not included in our alphabet */
                plaintext += ciphertextCharacter; /* directly add it to our plaintext without any decryption.            */
                continue; /* Stop here and jump to the next interation.                          */
            }

            const keyCharacter = this.keyword[j]; /* Store our current key character.  */
            const keyCharacterIndex = this.ALPHABET.indexOf(keyCharacter); /* Store it's index in the alphabet. */

            const indicesSum = ciphertextCharacterIndex - keyCharacterIndex + this.ALPHABET.length; /* Subtract both indices */
            /* and add the alphabets's length. */

            const cipherCharacterIndex = indicesSum % this.ALPHABET.length; /* If it's greater than the length of     */
            /* the alphabet we subtract it's length.  */

            const cipherCharacter = this.ALPHABET[cipherCharacterIndex]; /* We map the alphabet's letter to this index. */

            /*     console.log(
            `${input[i]}(${inputCharacterIndex}), ${key[j]}(${keyCharacterIndex}) =>
            ${inputCharacterIndex} - ${keyCharacterIndex} + 26 = ${indicesSum}
            ${indicesSum} % 26 = ${cipherCharacterIndex}
            => ${cipherCharacter}(${cipherCharacterIndex})`
            ); */

            j = j === this.keyword.length - 1 ? 0 : j + 1; /* If we reached the keyword's end start again  */
            /* from the beginning by setting it's pointer to 0. */

            plaintext += cipherCharacter; /* Finally add our current plaintext character to our dustedText. */
        }

        return plaintext;
    }
}

const temp = new InsertDustInString();
export default temp;
