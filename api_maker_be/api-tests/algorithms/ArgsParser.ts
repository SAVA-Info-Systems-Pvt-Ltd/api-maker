class ArgsParser {
    private DASH_REMOVE_REGEX = /^[-]*/gm;

    main(argv: string[]): any {
        argv = argv.slice(2); // Removing node/bin and called script name

        const parsedArgs = {};
        for (const arg of argv) {
            const arr = arg.split('=');
            const argName = this.removeDashFromKeyName(arr[0]);

            if (arr.length === 2) parsedArgs[argName] = this.getConvertedValue(arr[1]);
            else if (arr.length === 1) parsedArgs[argName] = true;
            else throw new Error(`Invalid argument passed with name '${argName}'. Received value is '${arg}'.`);
        }
        return parsedArgs;
    }

    private removeDashFromKeyName(keyName: string) {
        return (keyName || '').replace(this.DASH_REMOVE_REGEX, '');
    }

    private getConvertedValue(value: string) {
        if (value.trim().toUpperCase() === 'TRUE') return true;
        else if (value.trim().toUpperCase() === 'FALSE') return false;
        else if (value.trim().toUpperCase() === 'NULL') return null;
        else {
            const number = Number(value);
            if (isNaN(number)) return value;
            else return number;
        }
    }
}

const temp = new ArgsParser();
export default temp;
