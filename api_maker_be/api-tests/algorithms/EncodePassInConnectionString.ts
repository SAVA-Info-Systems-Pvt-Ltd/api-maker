class EncodePassInConnectionString {
    main(connectionString: string): string {
        const colonIndex = connectionString.indexOf(':', connectionString.indexOf(':') + 1);
        const atIndex = connectionString.lastIndexOf('@');
        if (atIndex < colonIndex) return connectionString; // password not found
        const passStr = connectionString.substring(colonIndex + 1, atIndex);
        const passStrEncoded = encodeURIComponent(passStr);
        const connStrWithEncodedPass = connectionString.replace(`:${passStr}@`, `:${passStrEncoded}@`);
        return connStrWithEncodedPass;
    }
}

const temp = new EncodePassInConnectionString();
export default temp;
