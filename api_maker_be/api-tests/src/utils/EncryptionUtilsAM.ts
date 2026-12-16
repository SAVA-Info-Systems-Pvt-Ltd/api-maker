import * as crypto from 'crypto';
import * as CryptoJS from 'crypto-js';
import S from '../../Settings';

class EncryptionUtilsAM {
    a; // algo // 'aes-256-cbc'
    i; // iv // Buffer.from('ttjE2YgyXdtT9o4g');

    getIv() {
        if (!this.i) this.i = Buffer.from(S.ML.m.SGeneralUtils.dc('U2FsdGVkX1+TPnoxpWZ0rSC3D4P8ioRewJ9ZjwwqK7vW+qh8HXk9mKvtejvJzWKY'));
        return this.i;
    }

    getAlgo() {
        if (!this.a) this.a = S.ML.m.SGeneralUtils.dc('U2FsdGVkX1+VB4raUWX8H1TPal0HPHn+2yXmt4KsK6U=');
        return this.a;
    }

    isDustAlgoSet = false;

    setInsertDustAlgo() {
        if (this.isDustAlgoSet) return;
        S.ML.m.InsertDustInString.keyword = S.ML.m.SGeneralUtils.dc('U2FsdGVkX18LRmhDK43DMrGZkM8ud+zfr5soEUEVMCSkrZ8ufw3/KxqlBZsGxsn8');
        S.ML.m.InsertDustInString.ALPHABET = S.ML.m.SGeneralUtils.dc('U2FsdGVkX1998WjkCoiPrijFkbYR5JOr0IMEMTSl/k2WxbhiNBi7ERSKBOx9pPsAHV3P2pv19b4tngL+YUsJnTw4XkJQ/uXrVWGamnOZHl/wUDHr4iyQhPgG3DBGzOz6fVwOC/X7POiTatkM5gTNlQ==');
        this.isDustAlgoSet = true;
    }

    /**
     * It will generate random encrypted string.
     * If password is not provided, it will give below error
     * TypeError: Cannot read properties of null (reading 'words')
     * Fix : provide STORE_JWT_SECRET_PUBLIC & STORE_JWT_SECRET in .env for test case running.
     */
    public getEncryptedStringAESRandom(obj: any, p: string): string {
        let setVal;
        if (typeof obj === 'string') setVal = obj;
        else if(typeof obj === 'number' || typeof obj === 'boolean') setVal = (obj).toString();
        else setVal = JSON.stringify(obj);

        // const memoryVal = S.ML.m.DH.aesEncryptMemo.get(setVal);
        // if (memoryVal && memoryVal[0] === p) return memoryVal[1];

        const returnVal = CryptoJS.AES.encrypt(setVal, p).toString();
        // if (setVal && setVal.length <= 1500) S.ML.m.DH.aesEncryptMemo.set(setVal, [p, returnVal]);
        return returnVal;
    }

    public getDecryptedStringAESRandom(encryptedStr: string, p: string) {
        // const memoryVal = S.ML.m.DH.aesDecryptStringMemo.get(encryptedStr);
        // if (memoryVal) return memoryVal;

        try {
            const decrypted = CryptoJS.AES.decrypt(encryptedStr, p);
            const decryptedStr = decrypted.toString(CryptoJS.enc.Utf8);
            // if (encryptedStr && encryptedStr.length <= 1500) S.ML.m.DH.aesDecryptStringMemo.set(encryptedStr, decryptedStr);
            return decryptedStr;
        } catch (e) {
            S.logger.log(e);
        }
    }

    public getDecryptedStringAESConstant(encryptedStr: string, p: string, throwError: boolean) {
        if (!encryptedStr) return;
        // const memoryVal = S.ML.m.DH.aesDecryptStringMemo.get(encryptedStr);
        // if (memoryVal) return memoryVal;

        try {
            this.setInsertDustAlgo();
            const removedDust = S.ML.m.InsertDustInString.removeDust(encryptedStr);
            const encryptedText = Buffer.from(removedDust, 'hex');
            const decipher = crypto.createDecipheriv(this.getAlgo(), <any>Buffer.from(p), this.getIv());
            let decrypted = decipher.update(<any>encryptedText);
            decrypted = Buffer.concat([<any>decrypted, decipher.final()]);
            const decryptedStr = decrypted.toString();

            // if (encryptedStr && encryptedStr.length <= 1500) S.ML.m.DH.aesDecryptStringMemo.set(encryptedStr, decryptedStr);
            return decryptedStr;
        } catch (e) {
            if (throwError) throw e;
            else S.logger.log(e);
        }
    }
}

const temp = new EncryptionUtilsAM();
export default temp;
